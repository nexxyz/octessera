//! MIDI Drum: an instrument slot whose assigned pads send MIDI notes instead of sound.
use crate::native_runner::InstrumentType;

use super::grid_assign::GridAssign;
use super::led_color::LedColor;
use super::pad::Pad;
use super::pad_stamp::toggle_pad_stamps;
use super::{MidiDrumDto, NativeInstrumentSlot, NativeRunner, Value};
use crate::native_menu::{
    NativeMenuMidiDrum, MIDI_DRUM_CHANNELS, MIDI_DRUM_NOTES, MIDI_DRUM_VELOCITIES,
};
use platform_core::MusicalEvent;
use serde_json::json;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct NativeMidiDrum {
    pub(crate) settings: NativeMenuMidiDrum,
    pub(super) assignments: Vec<NativeMidiDrumPad>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NativeMidiDrumPad {
    pub(super) pad: Pad,
    pub(super) note: u8,
    pub(super) velocity: u8,
}

impl NativeMidiDrum {
    pub(super) fn payload(&self) -> Value {
        let settings = &self.settings;
        json!({
            "enabled": settings.enabled,
            "channel": settings.channel,
            "gateMode": settings.gate.mode_wire(),
            "gateMs": settings.gate.ms,
            "gateNote": settings.gate.note,
            "tileNote": settings.pad_note,
            "tileVelocity": settings.pad_velocity,
            "assignments": self.assignments.iter().map(|assigned| {
                let (x, y) = assigned.pad.tile();
                json!({ "x": x, "y": y, "note": assigned.note, "velocity": assigned.velocity })
            }).collect::<Vec<_>>(),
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
        settings.gate.apply(
            midi_drum.gate_mode.as_deref(),
            midi_drum.gate_ms,
            midi_drum.gate_note.as_deref(),
        );
        if let Some(note) = midi_drum.tile_note {
            settings.pad_note = clamped(note.into(), MIDI_DRUM_NOTES) as u8;
        }
        if let Some(velocity) = midi_drum.tile_velocity {
            settings.pad_velocity = clamped(velocity.into(), MIDI_DRUM_VELOCITIES) as u8;
        }
        if let Some(assignments) = &midi_drum.assignments {
            self.assignments = assignments
                .iter()
                .filter_map(|assigned| {
                    Some(NativeMidiDrumPad {
                        pad: Pad::of_tile(assigned.x?.into(), assigned.y?.into()),
                        note: clamped(assigned.note?.into(), MIDI_DRUM_NOTES) as u8,
                        velocity: clamped(assigned.velocity?.into(), MIDI_DRUM_VELOCITIES) as u8,
                    })
                })
                .collect();
        }
    }

    fn stamp_on(&self, pad: Pad) -> NativeMidiDrumPad {
        NativeMidiDrumPad {
            pad,
            note: self.settings.pad_note,
            velocity: self.settings.pad_velocity,
        }
    }
}

fn clamped(value: u64, (min, max): (u16, u16)) -> u16 {
    value.clamp(min.into(), max.into()) as u16
}

fn set_clamped<T: TryFrom<i32>>(field: &mut T, value: i32, (min, max): (u16, u16)) {
    if let Ok(value) = T::try_from(value.clamp(min.into(), max.into())) {
        *field = value;
    }
}

/// The output channels of the enabled MIDI Drum slots, one bit per channel.
fn midi_drum_channels(instruments: &[NativeInstrumentSlot]) -> u16 {
    instruments
        .iter()
        .filter(|instrument| instrument.kind == InstrumentType::MidiDrum)
        .filter_map(NativeInstrumentSlot::midi_output_channel)
        .fold(0, |mask, channel| mask | 1 << channel)
}

/// The slots that are struck rather than pitched, one bit each.
pub(super) fn struck_slots(instruments: &[NativeInstrumentSlot]) -> u16 {
    let drum_channels = midi_drum_channels(instruments);
    instruments
        .iter()
        .take(platform_core::INSTRUMENT_COUNT)
        .enumerate()
        .filter(|(_, instrument)| instrument.is_struck(drum_channels))
        .fold(0, |slots, (slot, _)| slots | 1 << slot)
}

impl NativeInstrumentSlot {
    /// Whether its keys are hits, which nothing re-pitches: a Drum's, Sampler's or MIDI Drum's
    /// pads, and a MIDI Inst.'s notes on one of `drum_channels`, the channels MIDI Drums send on.
    fn is_struck(&self, drum_channels: u16) -> bool {
        self.kind.plays_pads()
            || self
                .midi_output_channel()
                .is_some_and(|channel| drum_channels & 1 << channel != 0)
    }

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

    /// The note an enabled MIDI Drum sends when Link plays `pad`, its length left to the Gate as
    /// the press lands; an unassigned pad sends nothing.
    pub(super) fn midi_drum_note_on(&self, pad: Pad) -> Option<MusicalEvent> {
        let channel = self.midi_output_channel()?;
        let assigned = self
            .midi_drum
            .assignments
            .iter()
            .find(|assigned| assigned.pad == pad)?;
        Some(MusicalEvent::NoteOn {
            channel,
            note: assigned.note,
            velocity: assigned.velocity,
            duration_ms: None,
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
            settings.pad_note, settings.pad_velocity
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
            ("midiDrum.tileNote", Some(value)) => {
                set_clamped(&mut settings.pad_note, value, MIDI_DRUM_NOTES);
            }
            ("midiDrum.tileVelocity", Some(value)) => {
                set_clamped(&mut settings.pad_velocity, value, MIDI_DRUM_VELOCITIES);
            }
            _ => return false,
        }
        let after = *settings;
        if (after.enabled, after.channel) != (before.enabled, before.channel) {
            self.release_instrument_keys(slot);
            self.with_menu_config(|menu, config| menu.show_instrument_label(config, slot));
        }
        if after != before {
            self.mark_fast_autosave_dirty();
        }
        true
    }

    /// Stamps the Note and velocity onto the pressed pad, or with Shift its row and with
    /// Shift+Fn its column; pressing a line that already carries exactly that stamp clears it.
    pub(super) fn handle_midi_drum_assignment_grid_press(
        &mut self,
        slot: usize,
        x: usize,
        y: usize,
    ) {
        let (pads, line) = self.stamp_line_pads(x, y);
        let Some(drum) = self
            .instruments
            .get_mut(slot)
            .filter(|instrument| instrument.kind == InstrumentType::MidiDrum && !pads.is_empty())
            .map(|instrument| &mut instrument.midi_drum)
        else {
            return;
        };
        let settings = drum.settings;
        let stamped = pads.iter().map(|pad| drum.stamp_on(*pad)).collect();
        let clear = toggle_pad_stamps(&mut drum.assignments, stamped, |assigned| assigned.pad);
        self.show_stamp_toast(
            clear,
            line,
            None,
            format!("N{} v{}", settings.pad_note, settings.pad_velocity),
        );
        self.mark_config_dirty();
    }

    /// Pads with the current stamp light white, other assigned pads dim, empty pads stay dark.
    pub(super) fn apply_midi_drum_assignment_overlay(&self, slot: usize, leds: &mut [LedColor]) {
        self.fill_leds(leds, LedColor::BLACK);
        let Some(drum) = self
            .instruments
            .get(slot)
            .map(|instrument| &instrument.midi_drum)
        else {
            return;
        };
        for assigned in &drum.assignments {
            let color = if *assigned == drum.stamp_on(assigned.pad) {
                LedColor::WHITE
            } else {
                LedColor::WHITE.dim(3)
            };
            self.set_pad_led(leds, assigned.pad, color);
        }
    }
}
