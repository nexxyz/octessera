use super::{
    action_item, bool_item, enum_item, enum_item_from_strings, group, number_item, pick_list,
    selected_index, shown_while, signal_item, text_item, NativeMenuAction, NativeMenuItem,
    NativeSampleAvailability,
};

mod drum;
mod fm;
mod midi;
mod midi_drum;
mod mixer;
mod pad_stamp_items;
mod pluck;
mod sampler;
mod synth;

use crate::instrument_presets::instrument_presets;
use crate::native_menu::{FactoryLoadKind, PlatformAction};
use crate::native_runner::{InstrumentType, NativeInstrumentSlot, NativeSampleBrowser};
use crate::timing_units::{note_unit_selection_index, NOTE_UNIT_OPTIONS};
use drum::drum_group;
pub(super) use drum::drum_sound_label;
pub(crate) use drum::drum_voice_labels;
use fm::fm_group;
use midi::midi_group;
pub(super) use midi_drum::gm_percussion_name;
use midi_drum::midi_drum_group;
use mixer::mixer_group;
use platform_core::{NoteBehavior, ShownWhile};
use pluck::pluck_group;
use realtime_engine::synth::SignalSource;
pub(crate) use sampler::sample_slot_playback_item;
use sampler::sampler_group;
use synth::synth_group;

/// The filter and envelope ranges every instrument's rows, their edits, and
/// loaded patches share.
pub(crate) const FILTER_RESONANCE: (i32, i32) = (0, 100);
pub(crate) const FILTER_ENV_AMOUNT_PCT: (i32, i32) = (-100, 100);
pub(crate) const FILTER_KEY_TRACKING_PCT: (i32, i32) = (0, 100);
pub(crate) const ENV_ATTACK_MS: (i32, i32) = (0, 5000);
pub(crate) const ENV_DECAY_MS: (i32, i32) = (0, 5000);
pub(crate) const ENV_SUSTAIN_PCT: (i32, i32) = (0, 100);
pub(crate) const ENV_RELEASE_MS: (i32, i32) = (0, 10000);

pub(super) struct InstrumentMenuConfig<'a> {
    pub(super) index: usize,
    pub(super) label: String,
    pub(super) slot: &'a NativeInstrumentSlot,
    pub(super) sample_availability: &'a [NativeSampleAvailability],
    pub(super) drum_voice: usize,
    pub(super) sample_favourite_dirs: &'a [String],
    pub(super) sample_builtin_favourite_dirs: &'a [String],
    pub(super) sample_browser: Option<&'a NativeSampleBrowser>,
}

pub(super) fn factory_load_group<'c>(
    kind: FactoryLoadKind,
    index: usize,
    label: &str,
    choices: impl IntoIterator<Item = (&'c str, &'c str)>,
) -> NativeMenuItem {
    pick_list(group(
        label,
        choices
            .into_iter()
            .map(|(id, label)| {
                action_item(
                    label,
                    format!("{}.{index}.{id}", kind.wire_name()),
                    NativeMenuAction::PlatformEffect(PlatformAction::FactoryInstrumentLoad {
                        kind,
                        slot: index,
                        id: id.into(),
                    }),
                )
            })
            .collect(),
    ))
}

/// The ends of the Gate row of a `kind`: it reaches Off at 0 only where the notes end on their own.
pub(crate) fn gate_ms_offered(kind: InstrumentType) -> (u16, u16) {
    let (min, max) = super::NOTE_GATE_MS;
    (
        if kind.notes_end_on_their_own() {
            0
        } else {
            min
        },
        max,
    )
}

/// The Gate rows a One-Shot pitched instrument and a MIDI Drum show: Gate Mode, then Gate in ms
/// mode or Gate Note in note mode. Where Gate starts at 10 ms, a saved Off plays as that.
fn gate_items(
    prefix: &str,
    gate: super::NativeMenuNoteGate,
    kind: InstrumentType,
) -> [NativeMenuItem; 2] {
    let mode = enum_item(
        "Gate Mode",
        format!("{prefix}.gateMode"),
        vec!["ms", "note"],
        usize::from(gate.by_note),
    );
    let length = if gate.by_note {
        enum_item(
            "Gate Note",
            format!("{prefix}.gateNote"),
            NOTE_UNIT_OPTIONS.to_vec(),
            note_unit_selection_index(gate.note),
        )
    } else {
        let (min, max) = gate_ms_offered(kind);
        number_item(
            "Gate",
            format!("{prefix}.gateMs"),
            i32::from(gate.ms.max(min)),
            i32::from(min),
            i32::from(max),
            10,
        )
    };
    [mode, length]
}

/// The Vel Scale and Vel Curve rows every instrument shows with its level or velocity rows.
fn velocity_shape_items(prefix: &str, shape: platform_core::VelocityShape) -> [NativeMenuItem; 2] {
    use crate::native_runner::velocity_shape::{
        curve_id, CURVE_FIELD, CURVE_IDS, MAX_SCALE_PCT, SCALE_FIELD,
    };
    [
        number_item(
            "Vel Scale",
            format!("{prefix}.{SCALE_FIELD}"),
            i32::from(shape.scale_pct),
            0,
            i32::from(MAX_SCALE_PCT),
            5,
        ),
        enum_item(
            "Vel Curve",
            format!("{prefix}.{CURVE_FIELD}"),
            CURVE_IDS.to_vec(),
            selected_index(&CURVE_IDS, curve_id(shape.curve)),
        ),
    ]
}

/// The Vibrato group every internal instrument shows next to its Bend rows: Rate Mode above the
/// Rate it switches, and Phase Lock under Rate Note, which only Note mode shows.
fn vibrato_group(
    prefix: &str,
    vibrato: &crate::native_runner::vibrato::NativeVibrato,
) -> NativeMenuItem {
    let voice_key = format!("{prefix}.vibrato");
    let rate = crate::native_runner::vibrato::rate_group();
    let mut fields = vec!["enabled"];
    for row in &crate::native_runner::vibrato::VIBRATO_ROWS {
        let field = row.path[0];
        if rate.fixed.first() == Some(&field) {
            fields.push(rate.mode);
        }
        fields.push(field);
        if rate.note.contains(&field) {
            fields.extend(rate.lock);
        }
    }
    let children = fields
        .into_iter()
        .filter(|field| !vibrato.hides(field))
        .filter_map(|field| {
            let item = vibrato_item(&voice_key, vibrato, field)?;
            Some(match field {
                "enabled" => item,
                _ => shown_while(ShownWhile::On("enabled"), item),
            })
        })
        .collect();
    group("Vibrato", children)
}

/// The Vibrato row `field` of `voice_key` (`instruments.0.vibrato`), shown or hidden by Rate Mode.
pub(crate) fn vibrato_item(
    voice_key: &str,
    vibrato: &crate::native_runner::vibrato::NativeVibrato,
    field: &str,
) -> Option<NativeMenuItem> {
    use crate::native_runner::vibrato::{rate_group, vibrato_row};
    let key = format!("{voice_key}.{field}");
    let rate = rate_group();
    Some(match field {
        "enabled" => bool_item("Enabled", key, vibrato.enabled),
        _ if rate.lock == Some(field) => bool_item("Phase Lock", key, vibrato.phase_lock),
        _ if rate.mode == field => enum_item(
            "Rate Mode",
            key,
            vec![rate.unit, "note"],
            usize::from(vibrato.by_note),
        ),
        _ => {
            let (index, row) = vibrato_row(&format!("vibrato.{field}"))?;
            super::voice_shaping_groups::shaping_item(voice_key, row, vibrato.values[index])
        }
    })
}

/// The Glide group a pitched internal instrument shows after Vibrato: Time, then Mode.
fn glide_group(
    prefix: &str,
    settings: &crate::native_runner::glide_unison::NativeGlideUnison,
) -> NativeMenuItem {
    use crate::native_runner::glide_unison::{GLIDE_MODES, GLIDE_TIME, GLIDE_UNISON_ROWS};
    group(
        "Glide",
        vec![
            super::voice_shaping_groups::shaping_item(
                prefix,
                &GLIDE_UNISON_ROWS[GLIDE_TIME],
                settings.values[GLIDE_TIME],
            ),
            enum_item(
                "Mode",
                format!("{prefix}.glide.mode"),
                GLIDE_MODES.to_vec(),
                usize::from(settings.legato),
            ),
        ],
    )
}

/// The Unison group an oscillator instrument shows after Glide: Voices, then Detune.
fn unison_group(
    prefix: &str,
    settings: &crate::native_runner::glide_unison::NativeGlideUnison,
) -> NativeMenuItem {
    use crate::native_runner::glide_unison::{GLIDE_UNISON_ROWS, UNISON_DETUNE, UNISON_VOICES};
    let [voices, detune] = [UNISON_VOICES, UNISON_DETUNE].map(|row| {
        super::voice_shaping_groups::shaping_item(
            prefix,
            &GLIDE_UNISON_ROWS[row],
            settings.values[row],
        )
    });
    let several = ShownWhile::AnyAbove {
        limit: 1,
        groups: &[&["unison.voices"]],
    };
    group("Unison", vec![voices, shown_while(several, detune)])
}

/// The factory presets of an instrument family as menu `(id, label)` choices.
pub(super) fn factory_preset_choices(
    family: &str,
) -> impl Iterator<Item = (&'static str, &'static str)> {
    instrument_presets(family)
        .iter()
        .map(|preset| (preset.id.as_str(), preset.label.as_str()))
}

/// The Type row's choices, in its order.
const INSTRUMENT_TYPES: [InstrumentType; InstrumentType::ALL.len()] = [
    InstrumentType::None,
    InstrumentType::Synth,
    InstrumentType::Sampler,
    InstrumentType::Midi,
    InstrumentType::Fm,
    InstrumentType::Pluck,
    InstrumentType::Drum,
    InstrumentType::MidiDrum,
];

fn bend_item(prefix: &str, bend_pct: i16) -> NativeMenuItem {
    number_item(
        "Bend",
        format!("{prefix}.bend"),
        i32::from(bend_pct),
        -100,
        100,
        1,
    )
}

fn name_items(prefix: &str, auto_name: bool, name: &str) -> [NativeMenuItem; 2] {
    [
        bool_item("Auto Label", format!("{prefix}.autoName"), auto_name),
        text_item("Name", format!("{prefix}.name"), name, 32),
    ]
}

/// The Vel Levels switch, then High, Medium and Low while it is on.
fn velocity_levels_group(prefix: &str, enabled: bool, velocities: [u8; 3]) -> NativeMenuItem {
    let switch = bool_item(
        "Enabled",
        format!("{prefix}.velocityLevelsEnabled"),
        enabled,
    );
    let rows = [("High", "high"), ("Medium", "medium"), ("Low", "low")]
        .into_iter()
        .zip(velocities)
        .filter(|_| enabled)
        .map(|((label, level), velocity)| {
            number_item(
                label,
                format!("{prefix}.velocityLevels.{level}"),
                i32::from(velocity),
                1,
                127,
                1,
            )
        });
    group("Vel Levels", std::iter::once(switch).chain(rows).collect())
}

pub(super) fn instrument_group(config: InstrumentMenuConfig<'_>) -> NativeMenuItem {
    let prefix = format!("instruments.{}", config.index);
    let mut children = vec![enum_item(
        "Type",
        format!("{prefix}.type"),
        INSTRUMENT_TYPES.map(InstrumentType::wire_name).to_vec(),
        INSTRUMENT_TYPES
            .iter()
            .position(|kind| *kind == config.slot.kind)
            .unwrap_or(0),
    )];
    if config.slot.kind == InstrumentType::None {
        children.extend(name_items(
            &prefix,
            config.slot.auto_name,
            &config.slot.name,
        ));
        return group(config.label.clone(), children);
    }
    let strikes = config.slot.kind.strikes();
    if !strikes {
        children.push(enum_item(
            "Note Mode",
            format!("{prefix}.noteBehavior"),
            vec!["oneshot", "hold"],
            selected_index(&["oneshot", "hold"], config.slot.note_behavior.wire_name()),
        ));
    }
    if strikes || config.slot.note_behavior != NoteBehavior::Hold {
        children.push(enum_item(
            "Note Off",
            format!("{prefix}.noteOff"),
            vec!["cut", "ignore"],
            usize::from(!config.slot.note_off_cuts),
        ));
    }
    if config.slot.note_behavior != NoteBehavior::Hold
        && matches!(
            config.slot.kind,
            InstrumentType::Synth
                | InstrumentType::Fm
                | InstrumentType::Pluck
                | InstrumentType::Midi
        )
    {
        children.extend(gate_items(&prefix, config.slot.gate, config.slot.kind));
    }
    let mut type_group = match config.slot.kind {
        InstrumentType::Synth => synth_group(&config, &prefix),
        InstrumentType::Fm => fm_group(&config, &prefix),
        InstrumentType::Pluck => pluck_group(&config, &prefix),
        InstrumentType::Drum => drum_group(&config, &prefix),
        InstrumentType::Sampler => sampler_group(&config, &prefix),
        InstrumentType::Midi => midi_group(&config, &prefix),
        InstrumentType::MidiDrum => midi_drum_group(&config, &prefix),
        InstrumentType::None => unreachable!("an empty slot returned above"),
    };
    let velocity_shape = velocity_shape_items(&prefix, config.slot.velocity_shape);
    let beside_vel_sens = type_group.children.iter_mut().find(|group| {
        group
            .children
            .iter()
            .filter_map(|row| row.key.as_deref())
            .any(|key| key.ends_with(".amp.velocitySensitivityPct"))
    });
    match beside_vel_sens {
        Some(level) => level.children.extend(velocity_shape),
        None => type_group.children.extend(velocity_shape),
    }
    type_group.children.push(super::typed_slot::defaults_item(
        &prefix,
        super::TypedSlot::Instrument(config.index),
    ));
    children.push(type_group);
    if config.slot.kind == InstrumentType::Midi {
        children.push(bend_item(&prefix, config.slot.bend_pct));
    }
    if config.slot.kind.sounds_internally() {
        children.push(mixer_group(&config, &prefix));
        children.push(signal_item(
            format!("signal.instrument.{}", config.index),
            SignalSource::Instrument(config.index),
        ));
        children.push(number_item(
            "Bend Range",
            format!("{prefix}.bendRange"),
            i32::from(config.slot.bend_range),
            0,
            i32::from(crate::native_runner::slot_bend::MAX_BEND_RANGE),
            1,
        ));
        children.push(bend_item(&prefix, config.slot.bend_pct));
        children.push(vibrato_group(&prefix, &config.slot.vibrato));
        if crate::native_runner::glide_unison::glides(config.slot.kind) {
            children.push(glide_group(&prefix, &config.slot.glide_unison));
        }
        if crate::native_runner::glide_unison::doubles(config.slot.kind) {
            children.push(unison_group(&prefix, &config.slot.glide_unison));
        }
        children.push(super::voice_shaping_groups::shaping_item(
            &prefix,
            &crate::native_runner::glide_unison::GLIDE_UNISON_ROWS
                [crate::native_runner::glide_unison::MAX_VOICES],
            config.slot.glide_unison.max_voices(),
        ));
    }
    children.extend(name_items(
        &prefix,
        config.slot.auto_name,
        &config.slot.name,
    ));
    children.push(group(
        "Slot Actions",
        vec![
            action_item(
                "Clone",
                format!("instruments.{}.clone", config.index),
                NativeMenuAction::CloneInstrument {
                    index: config.index,
                },
            ),
            action_item(
                "Reset",
                format!("instruments.{}.reset", config.index),
                NativeMenuAction::ResetInstrument {
                    index: config.index,
                },
            ),
        ],
    ));
    group(config.label.clone(), children)
}
