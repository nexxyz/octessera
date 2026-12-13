//! MIDI Clock Out keeps its 24 PPQN clock going while the transport rests, Start and Stop still
//! marking it, at the tempo set at the time; no clock goes out with Clock Out or MIDI off.

use crate::tests::support::FakeHost;
use crate::{HostMessage, NativeRunner, NativeRunnerConfig, PlaybackRuntime, RuntimeConfig};
use serde_json::{json, Value};
use std::time::Duration;

struct Rig {
    runner: NativeRunner,
    runtime: PlaybackRuntime,
    host: FakeHost,
}

impl Rig {
    fn new(midi_on: bool, clock_out: bool) -> Self {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        let mut payload: Value = crate::pi_default_config();
        let midi = &mut payload["runtimeConfig"]["midi"];
        midi["enabled"] = json!(midi_on);
        midi["outId"] = json!("out-1");
        midi["syncMode"] = json!("internal");
        midi["clockOutEnabled"] = json!(clock_out);
        payload["runtimeConfig"]["transport"]["bpm"] = json!(120);
        runner.apply_config_payload(payload).unwrap();
        runner.skip_startup_splash();
        let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
        let mut host = FakeHost::default();
        let startup = runner.messages_with_snapshot().unwrap();
        runtime
            .dispatch_runner_messages(startup, &mut runner, &mut host)
            .unwrap();
        runtime
            .dispatch_host_message(
                HostMessage::DeviceInput {
                    input: json!({"type": "other"}),
                    request_snapshot: None,
                },
                &mut runner,
                &mut host,
            )
            .unwrap();
        host.midi_messages.clear();
        Self {
            runner,
            runtime,
            host,
        }
    }

    fn press_play(&mut self) {
        for pressed in [true, false] {
            self.runtime
                .dispatch_host_message(
                    HostMessage::DeviceInput {
                        input: json!({"type": "button_s", "pressed": pressed}),
                        request_snapshot: None,
                    },
                    &mut self.runner,
                    &mut self.host,
                )
                .unwrap();
        }
    }

    fn rest_for(&mut self, millis: u64) {
        for _ in 0..millis {
            self.runtime
                .advance(1, &mut self.runner, &mut self.host)
                .unwrap();
        }
    }

    fn sent(&mut self, byte: u8) -> usize {
        let count = self
            .host
            .midi_messages
            .iter()
            .filter(|message| message.as_slice() == [byte])
            .count();
        self.host.midi_messages.clear();
        count
    }
}

#[test]
fn a_stopped_transport_keeps_sending_clock_at_the_tempo() {
    let mut rig = Rig::new(true, true);

    rig.rest_for(1000);

    assert_eq!(rig.sent(0xF8), 48);
    assert_eq!(
        rig.runtime.time_until_next_pulse().map(|d| d.as_millis()),
        Some(20)
    );
}

#[test]
fn a_tempo_change_while_stopped_changes_the_clock() {
    let mut rig = Rig::new(true, true);
    let mut payload = rig.runner.capture_config_snapshot().into_payload();
    payload["runtimeConfig"]["transport"]["bpm"] = json!(60);
    rig.runner.apply_config_payload(payload).unwrap();
    rig.runtime
        .dispatch_host_message(
            HostMessage::DeviceInput {
                input: json!({"type": "other"}),
                request_snapshot: None,
            },
            &mut rig.runner,
            &mut rig.host,
        )
        .unwrap();

    rig.rest_for(1000);

    assert_eq!(rig.sent(0xF8), 24);
}

#[test]
fn start_and_stop_mark_the_transport_while_the_clock_keeps_going() {
    let mut rig = Rig::new(true, true);
    rig.rest_for(100);
    rig.sent(0xF8);

    rig.press_play();
    assert_eq!(rig.sent(0xFA), 1);
    rig.rest_for(500);
    assert_eq!(rig.sent(0xF8), 24);

    rig.press_play();
    rig.rest_for(10);
    assert_eq!(rig.sent(0xFC), 1);
    rig.rest_for(1000);
    assert!(rig.sent(0xF8) >= 47);
}

#[test]
fn no_clock_goes_out_with_clock_out_off() {
    let mut rig = Rig::new(true, false);

    rig.rest_for(1000);

    assert_eq!(rig.sent(0xF8), 0);
    assert_eq!(rig.runtime.time_until_next_pulse(), None);
}

#[test]
fn no_clock_goes_out_with_midi_off() {
    let mut rig = Rig::new(false, true);

    rig.rest_for(1000);

    assert_eq!(rig.sent(0xF8), 0);
    assert_eq!(rig.runtime.time_until_next_pulse(), None);
}

#[test]
fn an_idle_clock_does_not_burst_after_a_pause_in_the_clock() {
    let mut rig = Rig::new(true, true);

    rig.runtime
        .advance_duration(Duration::from_millis(1000), &mut rig.runner, &mut rig.host)
        .unwrap();

    assert_eq!(rig.sent(0xF8), 48);
}
