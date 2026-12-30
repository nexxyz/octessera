//! Rewinds over live state while playing, as a DAW restarting its transport brings them: a MIDI
//! Start or Continue, a resync armed with Shift + Play on an external clock, or one layer's Restart
//! Layer tile, which land at the next bar line.

use super::super::*;
use super::clear_loop::looper_action;
use super::setup::LOOPER;
use super::{Run, TILES};
use crate::native_runner::held_keys::Sound;

/// A held key as the slot's held keys list it.
type LooperKey = (u8, Sound, bool, (Option<usize>, Option<u8>), u64, bool);

/// Restart Layer's column on the Launch page.
const RESTART_COLUMN: usize = 3;

impl Run {
    /// A MIDI Start, or a Continue, arriving while playing. Start rewinds, keeping only the keys
    /// a live key down on a layer without an Arp holds, as Pause does; on an external clock it
    /// then waits for the next clock, so exactly those keys are left held. Continue plays on.
    /// Only those the runtime takes count: a Start that rewound, and a Continue while the MIDI
    /// settings take Start and Stop, which changes nothing a run can see while playing. On the
    /// wire, one up to 250 ms after Octessera sent the same message would be taken as its echo
    /// and ignored, so it comes once that window has passed.
    pub(super) fn midi_start_or_continue(&mut self, at: &str, start: bool) {
        self.ensure_playing(at);
        let (byte, message) = if start {
            (0xFA, HostMessage::MidiRealtimeStart)
        } else {
            (0xFB, HostMessage::MidiRealtimeContinue)
        };
        let mut waited = 0;
        while self.wire.as_ref().is_some_and(|wire| wire.echoes(byte)) {
            assert!(waited < 1000, "{at}: the echo window never passed");
            self.pulse(&format!("{at}echo{waited}"));
            waited += 1;
        }
        let rings = self.ringing_keys();
        let midi = &self.runner.midi;
        let taken = midi.enabled && midi.respond_to_start_stop;
        // The wire's realtime bytes go through the runtime, which puts their output on the wire.
        if let Some(wire) = &mut self.wire {
            let messages = wire.midi_realtime(&mut self.runner, byte);
            self.hear_unwired(at, &messages);
        } else {
            let messages = self.runner.send(message).unwrap();
            self.hear(at, &messages);
        }
        if !start {
            self.counts.continues += usize::from(taken);
            return;
        }
        let transport = &self.runner.transport;
        let rewound = if self.external {
            transport.awaiting_external_downbeat
        } else {
            transport.current_ppqn_pulse == 0
        };
        assert_eq!(
            rewound, taken,
            "{at}: a MIDI Start the runtime takes rewinds"
        );
        if !rewound {
            return;
        }
        self.counts.starts += 1;
        if self.external {
            self.assert_rings(&format!("{at} Start"), &rings);
        }
        self.unsettle(true);
    }

    /// A resync while playing: Shift + Play on an external clock, else Restart Layer on a random
    /// layer, pressed on the Launch page, opened with Shift + Fn and left with Fn and the
    /// selected layer's tile. The clock then runs until it lands at the next bar line. A finger
    /// on a tile the page presses would be let up by its release: a scheduled resync (`lift`)
    /// lets it go first, so every seed resyncs, while a random one skips. A resync `on` a layer
    /// takes that layer's tile when it has a behavior; the Looper's is pressed on the Launch
    /// page on an external clock too, so every seed restarts it there.
    pub(super) fn resync(&mut self, at: &str, lift: bool, on: Option<usize>) {
        self.ensure_playing(at);
        let mut restarted = None;
        let shift_play = self.external && on != Some(LOOPER);
        let inputs = if shift_play {
            vec![
                json!({ "type": "button_shift", "pressed": true }),
                json!({ "type": "button_s", "pressed": true }),
                json!({ "type": "button_shift", "pressed": false }),
            ]
        } else {
            let lit = (0..LAYER_COUNT)
                .filter(|layer| self.runner.layers[*layer].behavior_id != "none")
                .map(|layer| (RESTART_COLUMN, layer))
                .collect::<Vec<_>>();
            if lit.is_empty() {
                return;
            }
            let (x, layer) = lit
                .iter()
                .copied()
                .find(|(_, layer)| Some(*layer) == on)
                .unwrap_or_else(|| lit[self.rng.below(lit.len() as u64) as usize]);
            restarted = Some(layer);
            // The left column is checked whole, so every selection does alike.
            let mut page = vec![(GRID_WIDTH - 1, 5), (x, layer)];
            page.extend((0..GRID_HEIGHT).map(|y| (0, y)));
            for (x, y) in page {
                let index = y * GRID_WIDTH + x;
                let Some(&finger) = self.fingers.get(&index) else {
                    continue;
                };
                if !lift {
                    return;
                }
                if self.lit[finger][index] {
                    self.set_tile(at, finger, index, false, self.step);
                } else {
                    self.finger(at, finger, index, false);
                }
            }
            let tap = |x: usize, y: usize| {
                [
                    json!({ "type": "grid_press", "x": x, "y": y }),
                    json!({ "type": "grid_release", "x": x, "y": y }),
                ]
            };
            let mut inputs = vec![
                json!({ "type": "button_shift", "pressed": true }),
                json!({ "type": "button_fn", "pressed": true }),
            ];
            inputs.extend(tap(GRID_WIDTH - 1, 5));
            inputs.extend([
                json!({ "type": "button_fn", "pressed": false }),
                json!({ "type": "button_shift", "pressed": false }),
            ]);
            inputs.extend(tap(x, layer));
            inputs.push(json!({ "type": "button_fn", "pressed": true }));
            inputs.extend(tap(0, self.selected));
            inputs.push(json!({ "type": "button_fn", "pressed": false }));
            inputs
        };
        for input in inputs {
            self.input(at, input);
        }
        assert_eq!(
            self.runner.active_play_mode,
            crate::native_runner::play_pages::ActivePlayMode::None,
            "{at}: the Launch page stays open"
        );
        let armed = |run: &Run| {
            let presses = &run.runner.play_live.waiting_presses;
            run.runner.transport.pending_resync || presses.iter().any(|one| *one != [None; 2])
        };
        // Before a Start's first clock a restart lands at once.
        let awaiting = self.runner.transport.awaiting_external_downbeat;
        assert!(armed(self) || awaiting, "{at}: no resync armed");
        self.counts.resyncs += 1;
        // The resync drains every key but the live keys' when it lands.
        self.unsettle(true);
        let at = format!("{at}~");
        // At the next bar line, or on a Start's downbeat still waiting for its clock.
        let pulses = if shift_play && awaiting {
            1
        } else {
            crate::timing_units::BAR_PULSES + u64::from(awaiting)
        };
        let mut landed_on = Vec::new();
        for _ in 0..pulses {
            if !armed(self) {
                break;
            }
            landed_on = self.looper_keys();
            self.pulse(&at);
        }
        assert!(!armed(self), "{at}: the resync never lands");
        self.unsettle(true);
        if shift_play || restarted == Some(LOOPER) {
            self.looper_lets_go_after_resync(&at, &landed_on);
        }
    }

    /// A resync of the Looper, on a Hold Sampler, after two presses recorded into its cleared
    /// loop, so no earlier recording of their pad and pitch ends their keys, each held across
    /// half of it: the first from step 1 to the middle, the second from there back to step 1.
    /// Whichever step the resync lands after, the loop shows one of them lit, and the restart's
    /// first step lights neither, so it has a replayed key to let go. The Looper goes back home
    /// after.
    pub(super) fn resync_a_covering_loop(&mut self, at: &str, step: usize) {
        self.ensure_playing(at);
        self.let_go_of_looper(at);
        let setup = self.loop_on_the_sampler(at);
        self.press(at, LOOPER, looper_action("setMode:overdub"));
        self.press(at, LOOPER, looper_action("clearLoop"));
        let (_, length) = self.looper_steps();
        let middle = 1 + length / 2;
        // Two tiles the Sampler stamps with different pads: on one pad they would share a key, and
        // the second tile's release would end the first one's replay. A tile whose pad an edit
        // cleared would play no key.
        let x = self.rng.below(GRID_WIDTH as u64 - 2) as usize;
        let from = self.rng.below(4) as usize * GRID_WIDTH + x;
        let pads = self.runner.pad_voices(2);
        let first = (from..TILES)
            .find(|tile| pads[*tile].is_some())
            .expect("the Sampler has a pad");
        let second = (first + 1..TILES)
            .find(|tile| pads[*tile].is_some() && pads[*tile] != pads[first])
            .expect("the Sampler has a second pad");
        for (from, to, tile) in [(1, middle, first), (middle, 1, second)] {
            self.after_looper_step(at, from);
            self.lift_elsewhere(at, None, tile, step);
            let (x, y) = (tile % GRID_WIDTH, tile / GRID_WIDTH);
            self.press(at, LOOPER, DeviceInput::GridPress { x, y });
            self.looper_held = Some((x, y));
            self.after_looper_step(at, to);
            self.let_go_of_looper(at);
        }
        self.resync(at, true, Some(LOOPER));
        self.loop_back_home(at, setup);
    }

    /// The Looper's next step and its loop's length, in steps.
    fn looper_steps(&self) -> (usize, usize) {
        match self.runner.layers[LOOPER].engine.state() {
            platform_core::NativeBehaviorState::Looper(state) => {
                (state.step_index, state.length_steps)
            }
            _ => panic!("layer {LOOPER} is no Looper"),
        }
    }

    /// Plays on until the Looper has just played its step `played`, early in the step after.
    fn after_looper_step(&mut self, at: &str, played: usize) {
        let (_, length) = self.looper_steps();
        let next = (played + 1) % length;
        let limit = 3 * length as u32 * self.runner.step_pulses_for_layer(LOOPER);
        let mut waited = 0;
        loop {
            let (before, _) = self.looper_steps();
            self.pulse(&format!("{at}l{waited}"));
            waited += 1;
            if before != next && self.looper_steps().0 == next {
                return;
            }
            assert!(
                waited < limit,
                "{at}: the Looper never plays its step {played}"
            );
        }
    }

    /// The keys the Looper holds, each with its slot.
    fn looper_keys(&self) -> Vec<(u8, LooperKey)> {
        (0..INSTRUMENT_COUNT as u8)
            .flat_map(|slot| {
                let keys = self.runner.held_keys.keys_of(slot).into_iter();
                keys.filter(|(_, _, holds, origin, ..)| *holds && origin.0 == Some(LOOPER))
                    .map(move |key| (slot, key))
            })
            .collect()
    }

    /// The Looper, which does not scan, plays what a resync restart changed at its next step, as
    /// it plays a press: a key it held when the resync landed (`landed_on`) and still holds a
    /// step later, not struck again since, has its tile lit or something else behind it, where
    /// the loop's own bound would let a note ring a loop on.
    fn looper_lets_go_after_resync(&mut self, at: &str, landed_on: &[(u8, LooperKey)]) {
        self.counts.looper_restarts += 1;
        self.counts.looper_resyncs += usize::from(!landed_on.is_empty());
        for _ in 0..self.runner.step_pulses_for_layer(LOOPER) {
            self.pulse(at);
        }
        let shown = (0..LAYER_COUNT)
            .map(|layer| self.shown(layer))
            .collect::<Vec<_>>();
        let keyboard = self.runner.keyboard_sounds();
        let held = self.looper_keys();
        for (slot, key) in held.into_iter().filter(|now| landed_on.contains(now)) {
            let (pitch, sound, _, origin, _, live) = key;
            assert!(
                self.backs(
                    (slot, pitch, sound.pad_voice()),
                    origin,
                    live,
                    &shown,
                    &keyboard
                ),
                "{at}: slot {slot} still holds pitch {pitch} as {sound:?} from {origin:?} a \
                 step after the Looper's resync, with its tile dark"
            );
        }
    }
}
