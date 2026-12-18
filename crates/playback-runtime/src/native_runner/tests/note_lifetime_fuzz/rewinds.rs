//! Rewinds over live state while playing, as a DAW restarting its transport brings them: a MIDI
//! Start or Continue, and a resync armed with Shift + Play on an external clock or on the Rate
//! page, which lands at the next bar line.

use super::super::*;
use super::Run;

/// The Rate page's columns, as the Play page spec gives them.
const RATE_COLUMNS: [&str; GRID_WIDTH] =
    ["1/32", "1/16T", "1/16", "1/8T", "1/8", "1/4T", "1/4", "1/2"];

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

    /// A resync while playing: Shift + Play on an external clock, else the lit Step Rate tile of
    /// a random layer pressed on the Rate page, opened with Shift + Fn and left with Fn and the
    /// selected layer's tile. The clock then runs until it lands at the next bar line. A finger
    /// on a tile the page presses would be let up by its release: a scheduled resync (`lift`)
    /// lets it go first, so every seed resyncs, while a random one skips.
    pub(super) fn resync(&mut self, at: &str, lift: bool) {
        self.ensure_playing(at);
        let inputs = if self.external {
            vec![
                json!({ "type": "button_shift", "pressed": true }),
                json!({ "type": "button_s", "pressed": true }),
                json!({ "type": "button_shift", "pressed": false }),
            ]
        } else {
            // A layer with a behavior whose Step Rate the page shows lit.
            let lit = (0..LAYER_COUNT)
                .filter(|layer| self.runner.layers[*layer].behavior_id != "none")
                .filter_map(|layer| {
                    let pulses = self.runner.layer_step_rate_pulses(layer);
                    let rate = crate::timing_units::note_unit_from_pulses(pulses);
                    let x = RATE_COLUMNS.iter().position(|column| *column == rate)?;
                    Some((x, layer))
                })
                .collect::<Vec<_>>();
            if lit.is_empty() {
                return;
            }
            let (x, layer) = lit[self.rng.below(lit.len() as u64) as usize];
            // The left column is checked whole, so every selection does alike.
            let mut page = vec![(GRID_WIDTH - 1, 3), (x, layer)];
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
            inputs.extend(tap(GRID_WIDTH - 1, 3));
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
            "{at}: the Rate page stays open"
        );
        let armed = |run: &Run| {
            run.runner.transport.pending_resync || run.runner.play_live.rate_resyncs.contains(&true)
        };
        assert!(armed(self), "{at}: no resync armed");
        self.counts.resyncs += 1;
        // The resync drains every key but the live keys' when it lands.
        self.unsettle(true);
        let at = format!("{at}~");
        // At the next bar line, or on a Start's downbeat still waiting for its clock.
        let pulses = if self.runner.transport.awaiting_external_downbeat {
            1
        } else {
            crate::timing_units::BAR_PULSES
        };
        for _ in 0..pulses {
            if !armed(self) {
                break;
            }
            self.pulse(&at);
        }
        assert!(!armed(self), "{at}: the resync never lands");
        self.unsettle(true);
    }
}
