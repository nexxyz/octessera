//! MIDI Drum: an instrument slot whose stamped tiles send MIDI notes instead of sound.
use crate::native_runner::InstrumentType;

use super::grid_assign::GridAssign;
use super::led_color::LedColor;
use super::tile_stamp::toggle_tile_stamps;
use super::{MidiDrumDto, NativeInstrumentSlot, NativeRunner, Value};
use crate::native_menu::{
    NativeMenuMidiDrum, MIDI_DRUM_CHANNELS, MIDI_DRUM_DURATION_MS, MIDI_DRUM_NOTES,
    MIDI_DRUM_VELOCITIES,
};
use platform_core::{MusicalEvent, TileTriggerIntent};
use serde_json::json;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct NativeMidiDrum {
    pub(crate) settings: NativeMenuMidiDrum,
    pub(super) assignments: Vec<NativeMidiDrumTile>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NativeMidiDrumTile {
    pub(super) x: usize,
    pub(super) y: usize,
    pub(super) note: u8,
    pub(super) velocity: u8,
}

impl NativeMidiDrum {
    pub(super) fn payload(&self) -> Value {
        let settings = &self.settings;
        json!({
            "enabled": settings.enabled,
            "channel": settings.channel,
            "durationMs": settings.duration_ms,
            "tileNote": settings.tile_note,
            "tileVelocity": settings.tile_velocity,
            "assignments": self.assignments.iter().map(|tile| json!({
                "x": tile.x,
                "y": tile.y,
                "note": tile.note,
                "velocity": tile.velocity,
            })).collect::<Vec<_>>(),
        })
    }

    pub(super) fn apply(&mut self, midi_drum: &MidiDrumDto) {
        let settings = &mut self.settings;
        if let Some(enabled) = midi_drum.enabled {
            settings.enabled = enabled;
        }
        if let Some(channel) = midi_drum.channel {
            settings.channel = clamped(channel.into(), MIDI_DRUM_CHANNELS) as u8;
        }
        if let Some(duration_ms) = midi_drum.duration_ms {
            settings.duration_ms = duration_across_off(duration_ms.into(), settings.duration_ms);
        }
        if let Some(note) = midi_drum.tile_note {
            settings.tile_note = clamped(note.into(), MIDI_DRUM_NOTES) as u8;
        }
        if let Some(velocity) = midi_drum.tile_velocity {
            settings.tile_velocity = clamped(velocity.into(), MIDI_DRUM_VELOCITIES) as u8;
        }
        if let Some(assignments) = &midi_drum.assignments {
            self.assignments = assignments
                .iter()
                .filter_map(|tile| {
                    Some(NativeMidiDrumTile {
                        x: tile.x?.into(),
                        y: tile.y?.into(),
                        note: clamped(tile.note?.into(), MIDI_DRUM_NOTES) as u8,
                        velocity: clamped(tile.velocity?.into(), MIDI_DRUM_VELOCITIES) as u8,
                    })
                })
                .collect();
        }
    }

    fn stamp_at(&self, x: usize, y: usize) -> NativeMidiDrumTile {
        NativeMidiDrumTile {
            x,
            y,
            note: self.settings.tile_note,
            velocity: self.settings.tile_velocity,
        }
    }
}

fn clamped(value: u64, (min, max): (u16, u16)) -> u16 {
    value.clamp(min.into(), max.into()) as u16
}

/// Duration `value` as it may be: 0 (Off) or 10 to 2000 ms. A value in the gap, as a 1 ms turn
/// past either end reaches, lands on the gap's far side from `before`.
fn duration_across_off(value: i32, before: u16) -> u16 {
    let (min, max) = MIDI_DRUM_DURATION_MS;
    match value {
        ..=0 => 0,
        value if value < i32::from(min) && before == 0 => min,
        value if value < i32::from(min) => 0,
        value => value.min(i32::from(max)) as u16,
    }
}

fn set_clamped<T: TryFrom<i32>>(field: &mut T, value: i32, (min, max): (u16, u16)) {
    if let Ok(value) = T::try_from(value.clamp(min.into(), max.into())) {
        *field = value;
    }
}

/// The output channels of the enabled MIDI Drum slots, one bit per channel.
pub(super) fn midi_drum_channels(instruments: &[NativeInstrumentSlot]) -> u16 {
    instruments
        .iter()
        .filter(|instrument| instrument.kind == InstrumentType::MidiDrum)
        .filter_map(NativeInstrumentSlot::midi_output_channel)
        .fold(0, |mask, channel| mask | 1 << channel)
}

impl NativeInstrumentSlot {
    /// The 0-based channel a MIDI Inst. or MIDI Drum slot sends on while it is enabled.
    pub(super) fn midi_output_channel(&self) -> Option<u8> {
        let (enabled, channel) = match self.kind {
            InstrumentType::Midi => (self.midi_enabled, self.midi_channel),
            InstrumentType::MidiDrum => (
                self.midi_drum.settings.enabled,
                self.midi_drum.settings.channel,
            ),
            InstrumentType::None
            | InstrumentType::Synth
            | InstrumentType::Fm
            | InstrumentType::Pluck
            | InstrumentType::Drum
            | InstrumentType::Sampler => return None,
        };
        enabled.then(|| channel.saturating_sub(1).min(15))
    }

    /// The note an enabled MIDI Drum sends when Link strikes a stamped tile; unstamped tiles
    /// send nothing.
    pub(super) fn midi_drum_note_on(&self, intent: &TileTriggerIntent) -> Option<MusicalEvent> {
        let channel = self.midi_output_channel()?;
        let tile = self
            .midi_drum
            .assignments
            .iter()
            .find(|tile| (tile.x, tile.y) == (intent.x, intent.y))?;
        Some(MusicalEvent::NoteOn {
            channel,
            note: tile.note,
            velocity: tile.velocity,
            duration_ms: Some(u32::from(self.midi_drum.settings.duration_ms))
                .filter(|duration_ms| *duration_ms > 0),
        })
    }
}

impl NativeRunner {
    pub(super) fn enter_midi_drum_assign(&mut self, slot: usize) {
        let Some(settings) = self
            .instruments
            .get(slot)
            .filter(|instrument| instrument.kind == InstrumentType::MidiDrum)
            .map(|instrument| instrument.midi_drum.settings)
        else {
            return;
        };
        self.grid_assign = Some(GridAssign::MidiDrum { slot });
        self.show_toast(format!(
            "N{} v{}: press tiles to assign",
            settings.tile_note, settings.tile_velocity
        ));
    }

    pub(super) fn fast_midi_drum_key(&mut self, slot: usize, key: &str, field: &str) -> bool {
        let number = self.menu.number_for_key(key);
        let enabled = self.menu.value_for_key(key).map(|value| value == "true");
        let Some(settings) = self
            .instruments
            .get_mut(slot)
            .map(|instrument| &mut instrument.midi_drum.settings)
        else {
            return false;
        };
        let before = *settings;
        match (field, number) {
            ("midiDrum.enabled", _) => settings.enabled = enabled.unwrap_or(settings.enabled),
            ("midiDrum.channel", Some(value)) => {
                set_clamped(&mut settings.channel, value, MIDI_DRUM_CHANNELS);
            }
            ("midiDrum.durationMs", Some(value)) => {
                settings.duration_ms = duration_across_off(value, settings.duration_ms);
            }
            ("midiDrum.tileNote", Some(value)) => {
                set_clamped(&mut settings.tile_note, value, MIDI_DRUM_NOTES);
            }
            ("midiDrum.tileVelocity", Some(value)) => {
                set_clamped(&mut settings.tile_velocity, value, MIDI_DRUM_VELOCITIES);
            }
            _ => return false,
        }
        let after = *settings;
        if field == "midiDrum.durationMs"
            && number.is_some_and(|value| value != i32::from(after.duration_ms))
        {
            self.menu
                .set_number_value_for_key(key, i32::from(after.duration_ms));
        }
        if (after.enabled, after.channel) != (before.enabled, before.channel) {
            self.with_menu_config(|menu, config| menu.show_instrument_label(config, slot));
        }
        if after != before {
            self.mark_fast_autosave_dirty();
        }
        true
    }

    /// Stamps the Note and Tile Vel onto the pressed tile, or with Shift its row and with
    /// Shift+Fn its column; pressing a line that already carries exactly that stamp clears it.
    pub(super) fn handle_midi_drum_assignment_grid_press(
        &mut self,
        slot: usize,
        x: usize,
        y: usize,
    ) {
        let (tiles, line) = self.stamp_line_tiles(x, y);
        let Some(drum) = self
            .instruments
            .get_mut(slot)
            .filter(|instrument| instrument.kind == InstrumentType::MidiDrum && !tiles.is_empty())
            .map(|instrument| &mut instrument.midi_drum)
        else {
            return;
        };
        let settings = drum.settings;
        let stamped = |x, y| NativeMidiDrumTile {
            x,
            y,
            note: settings.tile_note,
            velocity: settings.tile_velocity,
        };
        let clear = toggle_tile_stamps(
            &mut drum.assignments,
            &tiles,
            |tile| Some((tile.x, tile.y)),
            |tile, x, y| *tile == stamped(x, y),
            stamped,
        );
        self.show_stamp_toast(
            clear,
            line,
            None,
            format!("N{} v{}", settings.tile_note, settings.tile_velocity),
        );
        self.mark_config_dirty();
    }

    /// Tiles with the current stamp light white, other stamped tiles dim, empty tiles stay dark.
    pub(super) fn apply_midi_drum_assignment_overlay(&self, slot: usize, leds: &mut [LedColor]) {
        self.fill_leds(leds, LedColor::BLACK);
        let Some(drum) = self
            .instruments
            .get(slot)
            .map(|instrument| &instrument.midi_drum)
        else {
            return;
        };
        for tile in &drum.assignments {
            let color = if *tile == drum.stamp_at(tile.x, tile.y) {
                LedColor::WHITE
            } else {
                LedColor::WHITE.dim(3)
            };
            self.set_display_led(leds, tile.x, tile.y, color);
        }
    }
}
