//! The curve a source sweeps a number target along: the one its menu row steps by, linear for a
//! target whose row the settings hide now. Read from the key and the settings, since the rows
//! may still wait to catch up with a mode a source just flipped.

use super::fx_param_specs::fx_param_spec;
use super::glide_unison::glides;
use super::modulation::keys::parse_instrument_binding_key;
use super::play_fx::config::{play_fx_hidden_timing_row, play_fx_param_key};
use super::timing_rows::{timing_group, TimingSection};
use super::{InstrumentType, NativeRunner, NoteBehavior};
use crate::native_menu::{fx_param_curve, number_curve_for_key, NumberCurve};

impl NativeRunner {
    pub(super) fn target_curve(&self, key: &str) -> NumberCurve {
        if key.starts_with("mixer.") {
            return self.fx_target_curve(key).unwrap_or_default();
        }
        let curve = number_curve_for_key(key);
        if curve == NumberCurve::Linear {
            return curve;
        }
        let shown = if let Some((index, field)) = parse_instrument_binding_key(key) {
            self.shows_curved_instrument_row(index, field)
        } else if key.starts_with("play.fx.") {
            self.shows_play_fx_row(key)
        } else {
            !key.starts_with("layers.")
        };
        if shown {
            curve
        } else {
            NumberCurve::Linear
        }
    }

    /// The curve of a bus or master slot's row; `None` for a row of a type the slot does not
    /// have, one its timing Mode hides, or a key outside the slots.
    fn fx_target_curve(&self, key: &str) -> Option<NumberCurve> {
        let (_, slot_type, params, field) = self.fx_slot_for_key(key)?;
        let curve = fx_param_curve(fx_param_spec(slot_type, field)?);
        let hidden = curve != NumberCurve::Linear
            && timing_group(TimingSection::Fx, slot_type, field)
                .is_some_and(|group| group.slot_hides(params, field));
        (!hidden).then_some(curve)
    }

    /// Whether instrument `index` shows the ms or Hz row `field` now.
    fn shows_curved_instrument_row(&self, index: usize, field: &str) -> bool {
        let Some(slot) = self.instruments.get(index) else {
            return false;
        };
        if let Some(rate) = field.strip_prefix("vibrato.") {
            return slot.kind.sounds_internally() && !slot.vibrato.hides(rate);
        }
        match field {
            "gateMs" => {
                slot.note_behavior != NoteBehavior::Hold
                    && !slot.gate.by_note
                    && (slot.kind.is_pitched_voice() || slot.kind == InstrumentType::Midi)
            }
            "midiDrum.gateMs" => {
                slot.kind == InstrumentType::MidiDrum && !slot.midi_drum.settings.gate.by_note
            }
            "glide.timeMs" => glides(slot.kind),
            _ => {
                InstrumentType::from_voice_field(field) == Some(slot.kind)
                    && super::drum_config::voice_numeric_field(field).is_none_or(|(voice, _)| {
                        self.drum_selected_voices.get(index) == Some(&voice)
                    })
            }
        }
    }

    fn shows_play_fx_row(&self, key: &str) -> bool {
        let selected = &self.play_fx_selected;
        let stored = |param: &str| selected.params.get(param).copied();
        play_fx_param_key(key).is_some_and(|(fx_type, param)| {
            fx_type == selected.fx_type && !play_fx_hidden_timing_row(fx_type, &stored, param)
        })
    }
}
