//! The bend each engine slot, its Send MIDI copy and each MIDI channel holds, as the sinks heard
//! it. The engine hears only what the silence fence lets through, so a bend sent before its
//! silence is not held.

use super::super::silence_fence::engine_messages_after_silences;
use super::super::*;
use super::setup::PLAIN_SLOT;
use super::Run;
use realtime_engine::synth::{BEND_LSB, BEND_MSB, MIRROR_BEND_LSB, MIRROR_BEND_MSB};
use std::collections::BTreeMap;
use std::time::Instant;

const CENTER: u16 = 8192;
/// The MIDI Inst. slot, whose Bend row goes out on its MIDI channel.
const MIDI_SLOT: usize = 4;

#[derive(Default)]
pub(super) struct HeldBends {
    /// Each engine slot's last bend, MSB and LSB.
    engine: BTreeMap<u8, (u8, u8)>,
    /// Each engine slot's last Send MIDI copy, MSB and LSB.
    mirror: BTreeMap<u8, (u8, u8)>,
    /// Each MIDI channel's last bend MSB.
    midi: BTreeMap<u8, u8>,
    /// Bends heard away from center: Send MIDI copies and MIDI channel bends.
    pub(super) bent: (usize, usize),
}

impl HeldBends {
    pub(super) fn hear(&mut self, messages: &[RunnerMessage]) {
        for message in messages {
            let RunnerMessage::MidiEvents { events } = message else {
                continue;
            };
            for (channel, controller, value) in events.iter().filter_map(bend_cc) {
                if controller == BEND_MSB {
                    self.midi.insert(channel, value);
                    self.bent.1 += usize::from(value != 64);
                }
            }
        }
        for message in engine_messages_after_silences(messages) {
            let RunnerMessage::MusicalEvents { events } = message else {
                continue;
            };
            for (slot, controller, value) in events.iter().filter_map(bend_cc) {
                let (held, msb) = match controller {
                    BEND_MSB | BEND_LSB => (&mut self.engine, controller == BEND_MSB),
                    _ => (&mut self.mirror, controller == MIRROR_BEND_MSB),
                };
                let held = held.entry(slot).or_insert((64, 0));
                if msb {
                    held.0 = value;
                    self.bent.0 += usize::from(controller == MIRROR_BEND_MSB && value != 64);
                } else {
                    held.1 = value;
                }
            }
        }
    }

    /// Each engine slot's bend and its Send MIDI copy.
    fn engine_bends(&self) -> Vec<(u16, u16)> {
        let position = |held: &BTreeMap<u8, (u8, u8)>, slot| {
            held.get(&slot)
                .map_or(CENTER, |(msb, lsb)| u16::from(*msb) << 7 | u16::from(*lsb))
        };
        (0..INSTRUMENT_COUNT as u8)
            .map(|slot| (position(&self.engine, slot), position(&self.mirror, slot)))
            .collect()
    }

    /// After Panic or a patch load: every engine slot, its Send MIDI copy and every MIDI channel
    /// is back at center.
    pub(super) fn assert_at_rest(&self, at: &str) {
        let engine = self.engine_bends();
        assert!(
            engine.iter().all(|bends| *bends == (CENTER, CENTER)),
            "{at}: the engine or a Send MIDI copy still holds bends {engine:?}"
        );
        let midi = self
            .midi
            .iter()
            .filter(|(_, msb)| **msb != 64)
            .collect::<Vec<_>>();
        assert!(midi.is_empty(), "{at}: MIDI out still holds bends {midi:?}");
    }
}

fn bend_cc(event: &MusicalEvent) -> Option<(u8, u8, u8)> {
    match *event {
        MusicalEvent::Cc {
            channel,
            controller,
            value,
        } if [BEND_MSB, BEND_LSB, MIRROR_BEND_MSB, MIRROR_BEND_LSB].contains(&controller) => {
            Some((channel, controller, value))
        }
        _ => None,
    }
}

impl Run {
    /// The plain slot's and the MIDI Inst. slot's Bend rows bent, so Stop, Panic and a load have
    /// bends to deal with; the MIDI Inst.'s Bend row ramp runs to its end at once.
    pub(super) fn bend_a_row(&mut self, at: &str) {
        for slot in [PLAIN_SLOT, MIDI_SLOT] {
            for (key, value) in [("bendRange", 12), ("bend", 60)] {
                let key = format!("instruments.{slot}.{key}");
                if self.runner.menu.set_number_value_for_key(&key, value) {
                    self.runner.apply_or_schedule_menu_key(&key).unwrap();
                }
            }
        }
        // The ramp ends however long the edit took, so every pace sends the same.
        self.runner.finish_midi_row_ramps();
        self.runner.queue_slot_bends_at(Instant::now());
        let messages = self.runner.messages_without_snapshot().unwrap();
        self.hear(at, &messages);
    }

    /// Stop leaves every engine slot and its Send MIDI copy at its own bend: with no Link Bend
    /// lane in the fuzz, the bend it held before Stop.
    pub(super) fn engine_bends(&self) -> Vec<(u16, u16)> {
        self.sinks.bends.engine_bends()
    }
}
