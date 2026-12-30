use crate::events::MusicalEvent;
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::interpretation::{InterpretationProfile, TileTriggerIntent, TileTriggerKind};
use crate::interpretation_scan::{compute_degree, mapping_tile};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

crate::wire_name_enum! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
    // Loads through rename_all and saves through the names below; wire_name_enum_tables pins that they agree.
    #[serde(rename_all = "snake_case")]
    pub enum TriggerAction {
        None => "none",
        NoteOn => "note_on",
        NoteOff => "note_off",
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerTarget {
    pub action: TriggerAction,
    pub channel: u8,
    pub velocity: u8,
}

crate::wire_name_enum! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
    // Loads through rename_all and saves through the names below; wire_name_enum_tables pins that they agree.
    #[serde(rename_all = "snake_case")]
    pub enum RangeMode {
        Clamp => "clamp",
        Wrap => "wrap",
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MappingConfig {
    #[serde(rename = "baseMidiNote")]
    pub base_midi_note: i32,
    #[serde(rename = "startingMidiNote")]
    pub starting_midi_note: i32,
    #[serde(rename = "maxMidiNote")]
    pub max_midi_note: i32,
    #[serde(rename = "rangeMode")]
    pub range_mode: RangeMode,
    pub scale: Vec<i32>,
    #[serde(rename = "rowStepDegrees")]
    pub row_step_degrees: i32,
    #[serde(rename = "columnStepDegrees")]
    pub column_step_degrees: i32,
    pub activate: TriggerTarget,
    pub deactivate: TriggerTarget,
    pub stable: TriggerTarget,
    /// In Stamp mode each tile's note, by tile index from the lower left: a stamped tile plays
    /// its note whatever the scale, and an unstamped one plays nothing. None maps by the scale.
    /// Shared, so a mapping rebuilt with the same stamps copies none.
    #[serde(skip)]
    pub note_stamps: Option<Arc<[Option<u8>]>>,
    /// The layer's Intensity Amount and Offset, which turn a tile's intensity into the one its
    /// events carry on.
    #[serde(skip)]
    pub intensity: IntensityScale,
}

impl MappingConfig {
    /// The channel live presses play: Tile On's while it plays a note, None for none.
    pub(crate) fn live_channel(&self) -> Option<u8> {
        (self.activate.action == TriggerAction::NoteOn).then_some(self.activate.channel)
    }
}

/// A layer's Intensity Amount, in percent, and Offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IntensityScale {
    pub amount_pct: u8,
    pub offset: i32,
}

impl Default for IntensityScale {
    fn default() -> Self {
        Self {
            amount_pct: 100,
            offset: 0,
        }
    }
}

impl IntensityScale {
    /// `intensity` scaled by Amount and moved by Offset, inside 0..127.
    pub fn level(&self, intensity: u8) -> u8 {
        let scaled = (u32::from(intensity) * u32::from(self.amount_pct) + 50) / 100;
        (scaled as i32 + self.offset).clamp(0, 127) as u8
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MappingResult {
    pub events: Vec<MusicalEvent>,
    pub intents: Vec<TileTriggerIntent>,
    pub event_intents: Vec<TileTriggerIntent>,
    /// In Stamp mode the Offs of unstamped tiles, which carry no pitch: no event plays them, but
    /// a mono scan lane still ends its last note on one.
    pub unstamped_offs: Vec<TileTriggerIntent>,
}

pub fn default_mapping_config() -> MappingConfig {
    MappingConfig {
        base_midi_note: 24,
        starting_midi_note: 24,
        max_midi_note: 84,
        range_mode: RangeMode::Wrap,
        scale: vec![0, 3, 5, 7, 10],
        row_step_degrees: 3,
        column_step_degrees: 1,
        activate: TriggerTarget {
            action: TriggerAction::NoteOn,
            channel: 0,
            velocity: 96,
        },
        deactivate: TriggerTarget {
            action: TriggerAction::NoteOff,
            channel: 0,
            velocity: 96,
        },
        stable: TriggerTarget {
            action: TriggerAction::None,
            channel: 0,
            velocity: 96,
        },
        note_stamps: None,
        intensity: IntensityScale::default(),
    }
}

pub fn map_intents_to_musical_events(
    intents: &[TileTriggerIntent],
    config: &MappingConfig,
) -> MappingResult {
    let mut result = MappingResult::default();
    let MappingResult {
        events,
        intents: matched,
        event_intents,
        unstamped_offs,
    } = &mut result;
    let mut scale = None;
    for intent in intents {
        let intent = &TileTriggerIntent {
            intensity: config.intensity.level(intent.intensity),
            ..intent.clone()
        };
        let target = sanitize_target(target_for_kind(intent.kind, config));
        let note = match &config.note_stamps {
            Some(stamps) => match stamps
                .get(intent.y * GRID_WIDTH + intent.x)
                .copied()
                .flatten()
            {
                Some(note) => i32::from(note.min(127)),
                None => {
                    if target.action == TriggerAction::NoteOff {
                        unstamped_offs.push(intent.clone());
                    }
                    continue;
                }
            },
            None => {
                let (safe, notes) = scale.get_or_insert_with(|| {
                    let safe = validate_config(config);
                    let notes = scale_notes_in_range(&safe);
                    (safe, notes)
                });
                note_from_degree(intent.degree, notes, safe)
            }
        };
        match target.action {
            TriggerAction::None => continue,
            TriggerAction::NoteOff => {
                events.push(MusicalEvent::NoteOff {
                    channel: target.channel,
                    note: note as u8,
                });
                event_intents.push(intent.clone());
            }
            // As a MIDI note-on at velocity 0, a note-on at intensity 0 is a note-off, which
            // the tile's note count plays only while the tile has a note sounding.
            TriggerAction::NoteOn if intent.intensity == 0 => {
                events.push(MusicalEvent::NoteOff {
                    channel: target.channel,
                    note: note as u8,
                });
                event_intents.push(intent.clone());
            }
            TriggerAction::NoteOn => {
                events.push(MusicalEvent::NoteOn {
                    channel: target.channel,
                    note: note as u8,
                    velocity: target.velocity,
                    duration_ms: None,
                });
                matched.push(intent.clone());
                event_intents.push(intent.clone());
            }
        }
    }
    result
}

/// The tile whose press `config` plays nearest to `note`, with the note it plays: of two notes
/// equally near the lower one, of several tiles with it the lowest index. None below the lowest and
/// above the highest note any tile plays.
pub(crate) fn nearest_tile_for_note(
    profile: &InterpretationProfile,
    config: &MappingConfig,
    note: u8,
) -> Option<(usize, u8)> {
    let notes = tile_notes(profile, config);
    let played = || {
        let tiles = notes.iter().enumerate();
        tiles.filter_map(|(tile, played)| Some((tile, (*played)?)))
    };
    let (_, lowest) = played().min_by_key(|(_, played)| *played)?;
    let (_, highest) = played().max_by_key(|(_, played)| *played)?;
    if !(lowest..=highest).contains(&note) {
        return None;
    }
    played().min_by_key(|(tile, played)| (played.abs_diff(note), *played, *tile))
}

/// The note `config` plays each tile's press as, by tile index; None on an unstamped tile in Stamp
/// mode.
fn tile_notes(
    profile: &InterpretationProfile,
    config: &MappingConfig,
) -> [Option<u8>; GRID_WIDTH * GRID_HEIGHT] {
    if let Some(stamps) = &config.note_stamps {
        return std::array::from_fn(|index| {
            let (x, y) = (index % GRID_WIDTH, index / GRID_WIDTH);
            let (x, y) = mapping_tile(GRID_WIDTH, GRID_HEIGHT, x, y, &profile.state.tick);
            stamps.get(y * GRID_WIDTH + x).copied().flatten()
        });
    }
    let safe = validate_config(config);
    let scale_notes = scale_notes_in_range(&safe);
    std::array::from_fn(|index| {
        let (x, y) = (index % GRID_WIDTH, index / GRID_WIDTH);
        let degree = compute_degree(GRID_WIDTH, GRID_HEIGHT, x, y, profile);
        Some(note_from_degree(degree, &scale_notes, &safe) as u8)
    })
}

pub(crate) fn target_for_kind(kind: TileTriggerKind, config: &MappingConfig) -> &TriggerTarget {
    match kind {
        TileTriggerKind::Activate => &config.activate,
        TileTriggerKind::Deactivate => &config.deactivate,
        TileTriggerKind::Stable => &config.stable,
    }
}

fn note_from_degree(degree: i32, scale_notes: &[i32], config: &MappingConfig) -> i32 {
    if scale_notes.is_empty() {
        return clamp(
            config.base_midi_note,
            config.base_midi_note,
            config.max_midi_note,
        );
    }
    let start_index = nearest_scale_index(scale_notes, config.starting_midi_note);
    let target_index = start_index as i32 + degree;
    match config.range_mode {
        RangeMode::Wrap => scale_notes[modulo(target_index, scale_notes.len() as i32) as usize],
        RangeMode::Clamp => {
            scale_notes[clamp(target_index, 0, scale_notes.len() as i32 - 1) as usize]
        }
    }
}

fn validate_config(config: &MappingConfig) -> MappingConfig {
    let scale = if config.scale.is_empty() {
        vec![0]
    } else {
        config.scale.clone()
    };
    let base_midi_note = clamp(config.base_midi_note, 0, 127);
    let starting_midi_note = clamp(config.starting_midi_note, base_midi_note, 127);
    let max_midi_note = clamp(config.max_midi_note, base_midi_note, 127);
    MappingConfig {
        base_midi_note,
        starting_midi_note: clamp(starting_midi_note, base_midi_note, max_midi_note),
        max_midi_note,
        range_mode: config.range_mode,
        scale: scale.into_iter().map(|step| clamp(step, 0, 11)).collect(),
        row_step_degrees: config.row_step_degrees,
        column_step_degrees: config.column_step_degrees,
        activate: sanitize_target(&config.activate),
        deactivate: sanitize_target(&config.deactivate),
        stable: sanitize_target(&config.stable),
        note_stamps: None,
        intensity: config.intensity,
    }
}

fn sanitize_target(target: &TriggerTarget) -> TriggerTarget {
    TriggerTarget {
        action: target.action,
        channel: target.channel.min(15),
        velocity: target.velocity.clamp(1, 127),
    }
}

fn scale_notes_in_range(config: &MappingConfig) -> Vec<i32> {
    (config.base_midi_note..=config.max_midi_note)
        .filter(|note| {
            let pitch_class = note.rem_euclid(12);
            config.scale.contains(&pitch_class)
        })
        .collect()
}

fn nearest_scale_index(scale_notes: &[i32], note: i32) -> usize {
    scale_notes
        .iter()
        .enumerate()
        .min_by_key(|(_, candidate)| {
            let distance = (*candidate - note).abs();
            (distance, **candidate)
        })
        .map(|(index, _)| index)
        .unwrap_or(0)
}

#[cfg(test)]
fn note_matches_scale(note: u8, config: &MappingConfig) -> bool {
    let pitch_class = i32::from(note % 12);
    config.scale.contains(&pitch_class)
}

fn clamp(value: i32, min: i32, max: i32) -> i32 {
    value.max(min).min(max)
}

fn modulo(value: i32, base: i32) -> i32 {
    value.rem_euclid(base)
}

#[cfg(test)]
mod mapping_tests;
#[cfg(test)]
mod nearest_tile_tests;
#[cfg(test)]
mod note_stamp_tests;
