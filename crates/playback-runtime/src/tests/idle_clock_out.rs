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
        Self::build(midi_on, clock_out, bpm, Instant::now())
    }

    fn build(midi_on: bool, clock_out: bool, bpm: u32, base: Instant) -> Self {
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
            clock: Some(base),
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

/// Plays, pauses, continues, stops and plays again, with rests between.
fn run_transport_cycle(rig: &mut Rig) {
    rig.rest_for(237);
    rig.press_play();
    rig.rest_for(413);
    rig.press_play();
    rig.rest_for(311);
    rig.press_play();
    rig.rest_for(355);
    rig.press_play();
    rig.rest_for(290);
}

#[test]
fn clock_stamps_stay_ordered_and_keep_one_period_apart() {
    for bpm in [60, 120, 200, 240] {
        let period = Duration::from_secs_f64(2.5 / f64::from(bpm));
        let slack = Duration::from_micros(300);
        let mut rig = Rig::at_tempo(true, true, bpm);
        rig.host.midi_messages.clear();
        rig.host.midi_message_at.clear();
        run_transport_cycle(&mut rig);

        let sent = realtime(&rig);
        assert!(
            sent.windows(2).all(|pair| pair[0].1 <= pair[1].1),
            "{bpm}: stamps run backwards"
        );
        let mut last_clock: Option<Instant> = None;
        let mut resumed = None;
        for (byte, at) in &sent {
            match byte {
                0xFA | 0xFB => resumed = Some(*byte),
                0xF8 => {
                    if let Some(last) = last_clock {
                        let gap = at.duration_since(last);
                        match resumed.take() {
                            // The downbeat clock falls anywhere after the last idle one.
                            Some(0xFA) => assert!(gap <= period + slack, "{bpm}: {gap:?}"),
                            // Continue keeps the pulse phase it paused with, so its first clock
                            // comes whenever that runs out.
                            Some(_) => assert!(gap <= period * 2 + slack, "{bpm}: {gap:?}"),
                            None => assert!(
                                gap.abs_diff(period) < slack,
                                "{bpm}: {gap:?} after {:?}",
                                sent.iter().map(|(b, _)| *b).collect::<Vec<_>>()
                            ),
                        }
                    }
                    last_clock = Some(*at);
                }
                _ => {}
            }
        }
        let stop = sent.iter().find(|(byte, _)| *byte == 0xFC).unwrap().1;
        let after = sent.iter().find(|(byte, at)| *byte == 0xF8 && *at > stop);
        assert!(
            after.unwrap().1.duration_since(stop) <= period,
            "{bpm}: gap after Stop"
        );
    }
}

#[test]
fn playing_sends_one_clock_per_pulse_and_none_with_continue() {
    let mut rig = Rig::new(true, true);
    rig.rest_for(100);
    for cycle in 0..4 {
        rig.sent(0xF8);
        rig.host.midi_messages.clear();
        let from = rig.runtime.last_status().unwrap().current_ppqn_pulse;
        rig.press_play();
        let resume = if cycle == 0 { 0xFA } else { 0xFB };
        assert_eq!(rig.host.midi_messages.first(), Some(&vec![resume]));
        rig.rest_for(305 + 40 * cycle);
        let to = rig.runtime.last_status().unwrap().current_ppqn_pulse;
        let clocks = rig
            .host
            .midi_messages
            .iter()
            .filter(|message| message.as_slice() == [0xF8])
            .count() as u64;
        let downbeat = u64::from(resume == 0xFA);
        assert_eq!(clocks, to - from + downbeat, "cycle {cycle}");
        rig.press_play();
        rig.rest_for(150);
    }
}

#[test]
fn internal_pulse_stamps_are_the_same_with_clock_out_on_and_off() {
    let base = Instant::now();
    let stamps = |clock_out: bool| {
        let mut rig = Rig::build(true, clock_out, 120, base);
        run_transport_cycle(&mut rig);
        (
            rig.host.musical_event_at.clone(),
            rig.host.pad_event_at.clone(),
        )
    };

    let (on_events, on_hits) = stamps(true);
    let (off_events, off_hits) = stamps(false);

    assert!(!on_events.is_empty() || !on_hits.is_empty());
    assert_eq!(on_events, off_events);
    assert_eq!(on_hits, off_hits);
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
