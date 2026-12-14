use super::action_bindings::BindingTarget;
use super::modulation::source::ModulationSourceId;
use super::{param_binding_from_payload, param_binding_payload, NativeParamBinding, NativeRunner};
use crate::protocol::RunnerMessage;
use crate::runtime::{MidiControlChange, CHANNEL_PRESSURE, PITCH_BEND, POLY_PRESSURE};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub(super) const MIDI_CC_SLOT_COUNT: usize = 8;
const RESET_ALL_CONTROLLERS: u8 = 121;
const LEARN_TIMEOUT: Duration = Duration::from_secs(10);
/// How far past the middle between two options a CC must go, in options, to pick the next one.
const OPTION_HYSTERESIS: f64 = 0.25;

/// A CC value as a share of its target's range: 64 is the exact middle, so a bipolar target
/// reaches 0, and 0 and 127 are its ends. Pitch bend is the same over 14 bits: 8192 is the middle.
fn cc_normalized(controller: u8, value: u16) -> f64 {
    let (middle, top) = if controller == PITCH_BEND {
        (8192, 16383)
    } else {
        (64, 127)
    };
    if value <= middle {
        f64::from(value) / f64::from(middle * 2)
    } else {
        0.5 + f64::from(value - middle) / f64::from((top - middle) * 2)
    }
}

/// What a CC number is called on the menu: `PB` and `AT` for pitch bend and channel pressure.
fn cc_label(cc: u8) -> String {
    match cc {
        PITCH_BEND => "PB".into(),
        CHANNEL_PRESSURE => "AT".into(),
        cc => format!("CC {cc}"),
    }
}

/// On an option or on/off target a CC keeps the option it holds until it moves a quarter option
/// past the middle to the next one, so a knob resting on a boundary does not flicker.
fn option_hysteresis(binding: &NativeParamBinding, held: Option<f64>, normalized: f64) -> f64 {
    let options = match binding.kind.as_str() {
        "enum" => binding.options.len(),
        "bool" => 2,
        _ => return normalized,
    };
    let (Some(held), Some(last)) = (held, options.checked_sub(1).filter(|last| *last > 0)) else {
        return normalized;
    };
    let last = last as f64;
    let held_option = (held * last).round();
    if (normalized * last - held_option).abs() < 0.5 + OPTION_HYSTERESIS {
        held
    } else {
        normalized
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct NativeMidiCcMapping {
    pub(super) cc: u8,
    /// 0 listens on every channel, 1-16 on that channel.
    pub(super) channel: u8,
    pub(super) target: Option<NativeParamBinding>,
    /// The last value the slot received; live only, a loaded patch starts without one.
    pub(super) last_value: Option<u16>,
}

impl NativeMidiCcMapping {
    fn new(slot: usize) -> Self {
        Self {
            cc: u8::try_from(slot + 1).expect("MIDI CC slot fits a CC number"),
            channel: 0,
            target: None,
            last_value: None,
        }
    }

    fn listens_to(&self, change: &MidiControlChange) -> bool {
        self.cc == change.controller && (self.channel == 0 || self.channel == change.channel + 1)
    }
}

/// A Learn press waits for the next Control Change until Back or the timeout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MidiCcLearn {
    slot: usize,
    pub(super) expires_at: Instant,
}

pub(super) fn default_midi_cc_mappings() -> [NativeMidiCcMapping; MIDI_CC_SLOT_COUNT] {
    std::array::from_fn(NativeMidiCcMapping::new)
}

/// The slot of a `midiCc.N.target` picker.
pub(super) fn midi_cc_target_slot(target: &str) -> Option<usize> {
    let slot = target
        .strip_prefix("midiCc.")?
        .strip_suffix(".target")?
        .parse::<usize>()
        .ok()?;
    (slot < MIDI_CC_SLOT_COUNT).then_some(slot)
}

pub(super) fn midi_cc_mappings_payload(mappings: &[NativeMidiCcMapping]) -> Value {
    Value::Array(
        mappings
            .iter()
            .map(|mapping| {
                json!({
                    "cc": mapping.cc,
                    "channel": mapping.channel,
                    "target": param_binding_payload(mapping.target.as_ref()),
                })
            })
            .collect(),
    )
}

fn channel_from_menu(value: &str) -> u8 {
    value.parse::<u8>().map_or(0, |channel| channel.min(16))
}

impl NativeRunner {
    pub(super) fn apply_midi_cc_payload(&mut self, runtime: &Value) {
        let Some(slots) = runtime.get("midiCcMappings").and_then(Value::as_array) else {
            return;
        };
        for (mapping, value) in self.midi_cc_mappings.iter_mut().zip(slots) {
            if let Some(cc) = value.get("cc").and_then(Value::as_u64) {
                mapping.cc =
                    u8::try_from(cc.min(u64::from(CHANNEL_PRESSURE))).expect("clamped CC fits u8");
            }
            if let Some(channel) = value.get("channel").and_then(Value::as_u64) {
                mapping.channel = u8::try_from(channel.min(16)).expect("clamped channel fits u8");
            }
            mapping.target = value.get("target").and_then(param_binding_from_payload);
            mapping.last_value = None;
        }
    }

    pub(super) fn send_midi_control_change(
        &mut self,
        change: MidiControlChange,
    ) -> Result<Vec<RunnerMessage>, String> {
        if !self.midi.enabled {
            return self.messages_without_snapshot();
        }
        if change.controller >= PITCH_BEND && change.controller < POLY_PRESSURE {
            if let Some(learn) = self.midi_cc_learn.take() {
                self.learn_midi_cc(learn.slot, change);
                return self.messages_with_snapshot();
            }
            self.feed_midi_cc_slots(&change);
            if change.controller == PITCH_BEND {
                return self.send_keyboard_bend(change);
            }
            self.forward_keyboard_control(&change);
            return self.messages_without_snapshot();
        }
        self.forward_keyboard_control(&change);
        if change.controller >= POLY_PRESSURE {
            return self.messages_without_snapshot();
        }
        if change.controller == RESET_ALL_CONTROLLERS {
            self.reset_keyboard_bend(Some(change.channel));
            self.release_sustained_keys(Some(change.channel));
            self.reset_midi_cc_sources(&change);
            return self.messages_without_snapshot();
        }
        if change.lets_keys_up() {
            return self.send_all_notes_off(change.channel);
        }
        if change.controller == super::keyboard_sustain::SUSTAIN_PEDAL {
            self.move_sustain_pedal(&change);
        }
        if let Some(learn) = self.midi_cc_learn.take() {
            self.learn_midi_cc(learn.slot, change);
            return self.messages_with_snapshot();
        }
        self.feed_midi_cc_slots(&change);
        self.messages_without_snapshot()
    }

    /// Hands a CC, pitch bend or channel pressure to the CC In slots listening to it.
    fn feed_midi_cc_slots(&mut self, change: &MidiControlChange) {
        let value = if change.controller == PITCH_BEND {
            change.bend14()
        } else {
            u16::from(change.value)
        };
        let mut changed = false;
        for slot in 0..MIDI_CC_SLOT_COUNT {
            if self.midi_cc_mappings[slot].listens_to(change) {
                self.midi_cc_mappings[slot].last_value = Some(value);
                changed |= self.apply_midi_cc_source(slot);
            }
        }
        if changed {
            if let Err(error) = self.process_dirty_modulation_step(true) {
                self.show_modulation_unavailable(&error);
            }
        }
    }

    /// Reset All Controllers drops the latched values of the slots listening on its channel.
    fn reset_midi_cc_sources(&mut self, reset: &MidiControlChange) {
        let mut changed = false;
        for slot in 0..MIDI_CC_SLOT_COUNT {
            let mapping = &mut self.midi_cc_mappings[slot];
            let channel_heard = mapping.channel == 0 || mapping.channel == reset.channel + 1;
            if channel_heard && mapping.last_value.take().is_some() {
                let source = ModulationSourceId::midi_cc(slot).expect("validated MIDI CC slot");
                changed |= self.clear_runtime_source_input(source);
            }
        }
        if changed {
            if let Err(error) = self.process_dirty_modulation_step(true) {
                self.show_modulation_unavailable(&error);
            }
        }
    }

    pub(super) fn start_midi_cc_learn(&mut self, slot: usize) {
        if !self.midi.enabled {
            self.show_toast("Learn: MIDI is off");
            return;
        }
        let expires_at = Instant::now() + LEARN_TIMEOUT;
        self.midi_cc_learn = Some(MidiCcLearn { slot, expires_at });
        self.show_toast(format!("CC{}: send a CC", slot + 1));
        self.display.toast_expires_at = Some(expires_at);
    }

    /// Back cancels a waiting Learn; true when one was waiting.
    pub(super) fn cancel_midi_cc_learn(&mut self) -> bool {
        if self.midi_cc_learn.take().is_none() {
            return false;
        }
        self.show_toast("Learn canceled");
        true
    }

    pub(super) fn expire_midi_cc_learn(&mut self, now: Instant) {
        if self
            .midi_cc_learn
            .is_some_and(|learn| now >= learn.expires_at)
        {
            self.cancel_midi_cc_learn();
        }
    }

    fn learn_midi_cc(&mut self, slot: usize, change: MidiControlChange) {
        let channel = change.channel + 1;
        let mapping = &mut self.midi_cc_mappings[slot];
        mapping.cc = change.controller;
        mapping.channel = channel;
        self.menu
            .set_number_value_for_key(&format!("midiCc.{slot}.cc"), i32::from(change.controller));
        self.menu
            .set_enum_value_for_key(&format!("midiCc.{slot}.channel"), &channel.to_string());
        self.mark_fast_autosave_dirty();
        self.show_toast(format!(
            "CC{}: learned {} ch {channel}",
            slot + 1,
            cc_label(change.controller)
        ));
    }

    /// Sets the slot's modulation source from its last value; false without a target or value.
    pub(super) fn apply_midi_cc_source(&mut self, slot: usize) -> bool {
        let mapping = &self.midi_cc_mappings[slot];
        let (Some(binding), Some(value)) = (mapping.target.clone(), mapping.last_value) else {
            return false;
        };
        let normalized = cc_normalized(mapping.cc, value);
        let normalized = if binding.invert {
            1.0 - normalized
        } else {
            normalized
        };
        let source = ModulationSourceId::midi_cc(slot).expect("validated MIDI CC slot");
        let held = self.modulation_process.held_normalized(source);
        let normalized = option_hysteresis(&binding, held, normalized);
        self.set_runtime_source_input(source, binding, normalized)
    }

    pub(super) fn set_midi_cc_target(&mut self, slot: usize, binding: Option<NativeParamBinding>) {
        let mapping = &mut self.midi_cc_mappings[slot];
        mapping.target = binding;
        mapping.last_value = None;
        let invert = mapping
            .target
            .as_ref()
            .is_some_and(|binding| binding.invert);
        self.menu
            .set_bool_value_for_key(&format!("midiCc.{slot}.invert"), invert);
    }

    pub(super) fn apply_midi_cc_menu_key_fast(&mut self, key: &str) -> Option<bool> {
        let (slot, field) = key.strip_prefix("midiCc.")?.split_once('.')?;
        let slot = slot
            .parse::<usize>()
            .ok()
            .filter(|slot| *slot < MIDI_CC_SLOT_COUNT)?;
        let changed = match field {
            "cc" => {
                let current = self.midi_cc_mappings[slot].cc;
                let mut cc = u8::try_from(
                    self.menu
                        .number_for_key(key)?
                        .clamp(0, i32::from(CHANNEL_PRESSURE)),
                )
                .expect("clamped CC fits u8");
                let mut up = cc > current;
                while is_reserved_cc(cc) {
                    up &= cc < CHANNEL_PRESSURE;
                    cc = if up { cc + 1 } else { cc - 1 };
                }
                self.menu.set_number_value_for_key(key, i32::from(cc));
                super::menu_apply::fast::value_changed(&mut self.midi_cc_mappings[slot].cc, cc)
            }
            "channel" => {
                let channel = channel_from_menu(&self.menu.value_for_key(key)?);
                super::menu_apply::fast::value_changed(
                    &mut self.midi_cc_mappings[slot].channel,
                    channel,
                )
            }
            "invert" => {
                return Some(self.fast_binding_invert_key(BindingTarget::MidiCc(slot), key));
            }
            _ => return None,
        };
        if changed {
            self.mark_fast_autosave_dirty();
        }
        Some(true)
    }
}

/// All Sound Off, Reset All Controllers, All Notes Off and the channel mode changes act before
/// any CC In slot hears them.
fn is_reserved_cc(cc: u8) -> bool {
    cc == RESET_ALL_CONTROLLERS
        || MidiControlChange {
            channel: 0,
            controller: cc,
            value: 0,
            detail: 0,
        }
        .lets_keys_up()
}
