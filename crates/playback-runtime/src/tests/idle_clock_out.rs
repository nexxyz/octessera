//! MIDI Clock Out keeps its 24 PPQN clock going while the transport rests, Start and Stop still
//! marking it, at the tempo set at the time; no clock goes out with Clock Out or MIDI off.

use crate::tests::support::FakeHost;
use crate::{HostMessage, NativeRunner, NativeRunnerConfig, PlaybackRuntime, RuntimeConfig};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

struct Rig {
    runner: NativeRunner,
    runtime: PlaybackRuntime,
    host: FakeHost,
}

impl Rig {
    fn new(midi_on: bool, clock_out: bool) -> Self {
        Self::at_tempo(midi_on, clock_out, 120)
    }

    fn at_tempo(midi_on: bool, clock_out: bool, bpm: u32) -> Self {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        let mut payload: Value = crate::pi_default_config();
        let midi = &mut payload["runtimeConfig"]["midi"];
        midi["enabled"] = json!(midi_on);
        midi["outId"] = json!("out-1");
        midi["syncMode"] = json!("internal");
        midi["clockOutEnabled"] = json!(clock_out);
        payload["runtimeConfig"]["transport"]["bpm"] = json!(bpm);
        runner.apply_config_payload(payload).unwrap();
        runner.skip_startup_splash();
        let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
        let mut host = FakeHost {
            clock: Some(Instant::now()),
            ..FakeHost::default()
        };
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
            self.host.clock = self.host.clock.map(|now| now + Duration::from_millis(1));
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
    assert!(rig.runtime.time_until_next_pulse().unwrap() < Duration::from_millis(21));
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

/// The realtime bytes sent so far with their stamps, in the order they were handed over.
fn realtime(rig: &Rig) -> Vec<(u8, Instant)> {
    rig.host
        .midi_messages
        .iter()
        .zip(&rig.host.midi_message_at)
        .filter(|(message, _)| matches!(message.as_slice(), [0xF8 | 0xFA | 0xFB | 0xFC]))
        .map(|(message, at)| (message[0], at.expect("realtime bytes are stamped")))
        .collect()
}

#[test]
fn clock_stamps_stay_ordered_and_on_one_grid_across_start_and_stop() {
    for bpm in [60, 120, 200, 240] {
        let period = Duration::from_secs_f64(2.5 / f64::from(bpm));
        let mut rig = Rig::at_tempo(true, true, bpm);
        rig.host.midi_messages.clear();
        rig.host.midi_message_at.clear();
        rig.rest_for(237);
        rig.press_play();
        rig.rest_for(413);
        rig.press_play();
        rig.rest_for(311);
        rig.press_play();
        rig.rest_for(200);

        let sent = realtime(&rig);
        assert!(
            sent.windows(2).all(|pair| pair[0].1 <= pair[1].1),
            "{bpm}: stamps run backwards"
        );
        let stops: Vec<_> = sent.iter().filter(|(byte, _)| *byte == 0xFC).collect();
        assert_eq!(stops.len(), 1);
        let clocks: Vec<_> = sent
            .iter()
            .filter(|(byte, _)| *byte == 0xF8)
            .map(|(_, at)| *at)
            .collect();
        let worst = clocks
            .windows(2)
            .map(|pair| pair[1].duration_since(pair[0]).abs_diff(period))
            .max()
            .unwrap();
        assert!(
            worst < Duration::from_micros(300),
            "{bpm}: interval off by {worst:?}"
        );
        for resume in [0xFA, 0xFB] {
            let marks: Vec<_> = sent.iter().filter(|(byte, _)| *byte == resume).collect();
            assert_eq!(marks.len(), 1);
            assert!(
                clocks.contains(&marks[0].1),
                "{bpm}: {resume:#x} is not on a clock"
            );
        }
        let stop = stops[0].1;
        let first_after = clocks.iter().find(|clock| **clock > stop).unwrap();
        assert!(
            first_after.duration_since(stop) <= period,
            "{bpm}: clock gap after Stop"
        );
    }
}

#[test]
fn a_stalled_runtime_catches_its_clocks_up_at_their_own_times() {
    let mut rig = Rig::new(true, true);
    rig.rest_for(50);
    rig.host.midi_messages.clear();
    rig.host.midi_message_at.clear();

    rig.host.clock = rig.host.clock.map(|now| now + Duration::from_millis(500));
    rig.runtime
        .advance(500, &mut rig.runner, &mut rig.host)
        .unwrap();

    let sent = realtime(&rig);
    assert_eq!(sent.len(), 24);
    let worst = sent
        .windows(2)
        .map(|pair| {
            pair[1]
                .1
                .duration_since(pair[0].1)
                .abs_diff(Duration::from_micros(20_833))
        })
        .max()
        .unwrap();
    assert!(worst < Duration::from_micros(300), "{worst:?}");
}
