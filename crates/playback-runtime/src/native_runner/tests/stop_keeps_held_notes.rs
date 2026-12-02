use super::*;
use crate::tests::support::FakeHost;
use crate::{HostMessage, PlaybackRuntime, RuntimeConfig};

const MIDI_CHANNEL: u8 = 2;

/// A Hold Synth on a Keys layer and a Hold MIDI instrument on another, behind the runtime.
struct Held {
    runtime: PlaybackRuntime,
    runner: NativeRunner,
    host: FakeHost,
}

impl Held {
    fn new() -> Self {
        let mut runner = NativeRunner::new(NativeRunnerConfig {
            behavior_id: "keys".into(),
            ..NativeRunnerConfig::default()
        })
        .unwrap();
        runner.test_set_midi_enabled(true);
        runner.midi.output_id = Some("out-1".into());
        runner.instruments[0].note_behavior = NoteBehavior::Hold;
        runner.instruments[1].kind = InstrumentType::Midi;
        runner.instruments[1].note_behavior = NoteBehavior::Hold;
        runner.instruments[1].midi_enabled = true;
        runner.instruments[1].midi_channel = MIDI_CHANNEL + 1;
        runner.layers[1].link.note_preview = true;
        runner.layers[1].link.activate_slot = 1;
        runner.select_layer_behavior(1, "keys").unwrap();
        runner.transport.transport = RuntimeTransportState::Playing;
        runner.menu.rebuild(runner.menu_config());
        runner.sync_engine_runtime_config();
        let mut held = Self {
            runtime: PlaybackRuntime::new(RuntimeConfig::default()),
            runner,
            host: FakeHost::default(),
        };
        held.input(json!({ "type": "other" }));
        held
    }

    fn input(&mut self, input: Value) {
        self.runtime
            .dispatch_host_message(
                HostMessage::DeviceInput {
                    input,
                    request_snapshot: None,
                },
                &mut self.runner,
                &mut self.host,
            )
            .unwrap();
    }

    fn tile(&mut self, x: usize, pressed: bool) {
        let kind = if pressed {
            "grid_press"
        } else {
            "grid_release"
        };
        self.input(json!({ "type": kind, "x": x, "y": 3 }));
    }

    fn synth_offs(&self) -> usize {
        let offs = self.host.musical_events.iter();
        offs.filter(|event| matches!(event, MusicalEvent::NoteOff { channel: 0, .. }))
            .count()
    }

    fn midi_ends(&self) -> usize {
        let ends = self.host.midi_messages.iter();
        ends.filter(|bytes| {
            bytes.first() == Some(&(0x80 | MIDI_CHANNEL))
                || bytes.as_slice() == [0xB0 | MIDI_CHANNEL, 123, 0]
        })
        .count()
    }
}

/// A plain Hold note on an internal and on a MIDI instrument, its finger held through Pause or
/// Stop, keeps sounding until its finger-up, which ends it once.
#[test]
fn pause_and_stop_keep_a_held_note_sounding_until_its_finger_up() {
    for stop in [false, true] {
        let mut held = Held::new();
        held.tile(2, true);
        held.runner.select_active_layer(1).unwrap();
        held.tile(4, true);
        assert_eq!(held.host.musical_events.len(), 1);
        assert_eq!(held.host.midi_messages.last(), Some(&vec![0x92, 66, 96]));

        if stop {
            held.input(json!({ "type": "button_shift", "pressed": true }));
        }
        held.input(json!({ "type": "button_s", "pressed": true }));
        held.input(json!({ "type": "button_shift", "pressed": false }));
        assert_eq!(held.host.silence_calls, 0, "stop: {stop}");
        assert_eq!(
            (held.synth_offs(), held.midi_ends()),
            (0, 0),
            "stop: {stop}"
        );

        held.tile(2, false);
        held.tile(4, false);
        assert_eq!(
            (held.synth_offs(), held.midi_ends()),
            (1, 1),
            "stop: {stop}"
        );
    }
}

fn synth_note_offs(messages: &[RunnerMessage]) -> usize {
    let events = routed_events(messages, false);
    let offs = events.iter();
    offs.filter(|event| matches!(event, MusicalEvent::NoteOff { .. }))
        .count()
}

/// An external Start from Paused and the armed bar resync rewind as Play from Stopped does: a
/// finger still down keeps its note until its finger-up.
#[test]
fn external_start_from_paused_and_bar_resync_keep_a_held_note() {
    for resync in [false, true] {
        let mut runner = NativeRunner::new(NativeRunnerConfig {
            behavior_id: "keys".into(),
            ..NativeRunnerConfig::default()
        })
        .unwrap();
        runner.test_set_midi_enabled(true);
        runner.instruments[0].note_behavior = NoteBehavior::Hold;
        runner.transport.sync_source = SyncSource::External;
        runner.midi.clock_in_enabled = true;
        runner.transport.transport = RuntimeTransportState::Playing;
        runner.sync_engine_runtime_config();
        device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));

        let messages = if resync {
            runner.transport.current_ppqn_pulse = 90;
            runner.transport.pending_resync = true;
            runner
                .send(HostMessage::MidiRealtimeClock {
                    pulses: 8,
                    arrival: None,
                })
                .unwrap()
        } else {
            runner.transport.transport = RuntimeTransportState::Paused;
            runner.send(HostMessage::MidiRealtimeStart).unwrap()
        };
        assert_eq!(synth_note_offs(&messages), 0, "resync: {resync}");
        assert!(!runner.transport.pending_resync);

        let released = device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": 2, "y": 3 }),
        );
        assert_eq!(synth_note_offs(&released), 1, "resync: {resync}");
    }
}
