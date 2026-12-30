//! The bend each engine slot, its Send MIDI copy and each MIDI channel holds, as the sinks heard
//! it. The engine hears only what the silence fence lets through, so a bend sent before its
//! silence is not held.

use super::super::silence_fence::engine_messages_after_silences;
use super::super::*;
use super::menu_edits::{menu_pick, menu_pick_value};
use super::setup::{PLAIN_SLOT, WANDERER, WANDERER_SLOT};
use super::Run;
use platform_core::DeviceInput;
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
    /// Each MIDI channel's last bend, MSB and LSB.
    midi: BTreeMap<u8, (u8, u8)>,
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
                let held = self.midi.entry(channel).or_insert((64, 0));
                if controller == BEND_MSB {
                    held.0 = value;
                    self.bent.1 += usize::from(value != 64);
                } else if controller == BEND_LSB {
                    held.1 = value;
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

    /// Each MIDI channel's last bend, MSB and LSB.
    pub(super) fn midi_bends(&self) -> BTreeMap<u8, (u8, u8)> {
        self.midi.clone()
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
            .filter(|(_, bend)| **bend != (64, 0))
            .collect::<Vec<_>>();
        assert!(midi.is_empty(), "{at}: MIDI out still holds bends {midi:?}");
    }
}

/// Whether `message` puts a bend on MIDI out.
pub(super) fn sends_midi_bend(message: &RunnerMessage) -> bool {
    matches!(message, RunnerMessage::MidiEvents { events } if events.iter().any(|event| bend_cc(event).is_some()))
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
    /// bends to deal with; the MIDI Inst.'s Bend row ramp runs to its end at once. A type change
    /// that took the MIDI Inst. slot off MIDI is undone first, so it has a channel to bend.
    pub(super) fn bend_a_row(&mut self, at: &str) {
        if self.runner.instruments[MIDI_SLOT].kind != InstrumentType::Midi {
            menu_pick_value(
                &mut self.runner,
                &format!("instruments.{MIDI_SLOT}.type"),
                "midi",
            );
        }
        for slot in [PLAIN_SLOT, MIDI_SLOT] {
            for (key, value) in [("bendRange", 12), ("bend", 60)] {
                let key = format!("instruments.{slot}.{key}");
                self.runner.catch_up_menu();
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

    /// A tap on the wanderer's bottom row, which Note Preview plays, so its slot's Bend lane
    /// holds the slot away from center when nothing it played since the last rest did.
    pub(super) fn bend_the_lane(&mut self, at: &str, step: usize) {
        if self.engine_bends()[WANDERER_SLOT] != (CENTER, CENTER) {
            return;
        }
        self.lift_elsewhere(at, None, 0, step);
        for input in [
            DeviceInput::GridPress { x: 0, y: 0 },
            DeviceInput::GridRelease { x: 0, y: 0 },
        ] {
            self.press(at, WANDERER, input);
        }
    }

    /// Taps along the wanderer's top row, played on the MIDI Inst., unmuted meanwhile, until the
    /// wanderer's Y Bend lane bends it off the bend its Bend row left on its MIDI channel. Note
    /// Preview plays each tap at once; a game leaves a press to the behavior, whose next step plays
    /// it. Only the On row goes there: the Off row stays on its own slot, which leaves the notes
    /// of a step sounding by design until Stop, and the Hold row plays there meanwhile, so the
    /// layer's Bend lane keeps its bend on that slot too.
    /// `point_the_wanderer` takes the row home after Stop. True when the lane moved the MIDI
    /// channel's bend.
    pub(super) fn bend_the_midi_lane(&mut self, at: &str, step: usize) -> bool {
        let channel = self.runner.instruments[MIDI_SLOT].midi_output_channel();
        let held = |run: &Self| {
            channel.and_then(|channel| run.sinks.bends.midi_bends().get(&channel).copied())
        };
        // A wheel can hold the channel at the end of its bend, where no lane moves it further.
        self.center_wheels_on(at, MIDI_SLOT);
        let before = held(self);
        if before.is_none() {
            return false;
        }
        // A muted slot gets no lane bend.
        let muted = self.runner.instrument_muted(MIDI_SLOT);
        if muted {
            self.runner.toggle_instrument_mute(MIDI_SLOT);
        }
        self.point_the_wanderer(at, MIDI_SLOT);
        let y = GRID_HEIGHT - 1;
        for x in 0..GRID_WIDTH {
            if held(self) != before {
                break;
            }
            self.lift_elsewhere(at, None, y * GRID_WIDTH + x, step);
            for input in [
                DeviceInput::GridPress { x, y },
                DeviceInput::GridRelease { x, y },
            ] {
                self.press(at, WANDERER, input);
            }
            if self.wanderer_plays_a_game() {
                let pulses = self.runner.step_pulses_for_layer(WANDERER);
                for offset in 0..pulses {
                    self.pulse(&format!("{at}b{x}.{offset}"));
                }
            }
        }
        let bent = held(self) != before;
        if muted {
            self.runner.toggle_instrument_mute(MIDI_SLOT);
            let messages = self.runner.messages_without_snapshot().unwrap();
            self.hear(at, &messages);
        }
        bent
    }

    /// Whether the wanderer is a game, which plays no press live.
    fn wanderer_plays_a_game(&self) -> bool {
        let behavior = self.runner.layers[WANDERER].engine.behavior();
        behavior.play_style() == platform_core::PlayStyle::Game
    }

    /// The wanderer's On row, which plays a tap, on `slot`, as the menu points it.
    pub(super) fn point_the_wanderer(&mut self, at: &str, slot: usize) {
        let row = format!("layers.{WANDERER}.link.mapping");
        let hold = |runner: &mut NativeRunner, action| {
            menu_pick_value(runner, &format!("{row}.stable.action"), action);
        };
        if slot != WANDERER_SLOT {
            hold(&mut self.runner, "note_on");
        }
        let key = format!("{row}.activate.slot");
        menu_pick(&mut self.runner, &key, slot as u64 + 1);
        if slot == WANDERER_SLOT {
            hold(&mut self.runner, "none");
        }
        let messages = self.runner.messages_without_snapshot().unwrap();
        self.hear(at, &messages);
    }

    /// Each engine slot's bend and its Send MIDI copy, as the engine heard them.
    pub(super) fn engine_bends(&self) -> Vec<(u16, u16)> {
        self.sinks.bends.engine_bends()
    }

    /// The bends Stop leaves each engine slot and its Send MIDI copy at, each slot's own: the
    /// wanderer's slot, which only its Y Bend lane bends, back at center, every other slot where
    /// it is, as the wanderer's lane bends the MIDI Inst. only while it plays MIDI. Also whether
    /// the lane holds the wanderer's slot away from center now, so Stop has a lane bend to take
    /// back.
    pub(super) fn own_bends_after_stop(&self) -> (Vec<(u16, u16)>, bool) {
        let mut bends = self.engine_bends();
        let lane_bent = bends[WANDERER_SLOT] != (CENTER, CENTER);
        bends[WANDERER_SLOT] = (CENTER, CENTER);
        (bends, lane_bent)
    }
}
