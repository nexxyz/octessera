//! The tempo anchors a played patch sends the host's engine clock, as the host gets them: their
//! kind, their pulse and the time they are stamped with.

use super::*;
use crate::protocol::TempoAnchor;
use crate::tests::support::FakeHost;
use crate::{PlaybackRuntime, RuntimeConfig};
use std::time::{Duration, Instant};

/// One pulse at 120 BPM.
const PULSE: Duration = Duration::from_micros(20_833);

fn input(
    runtime: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    host: &mut FakeHost,
    input: Value,
) {
    runtime
        .dispatch_host_message(
            HostMessage::DeviceInput {
                input,
                request_snapshot: None,
            },
            runner,
            host,
        )
        .unwrap();
}

fn press_play(runtime: &mut PlaybackRuntime, runner: &mut NativeRunner, host: &mut FakeHost) {
    for pressed in [true, false] {
        input(
            runtime,
            runner,
            host,
            json!({ "type": "button_s", "pressed": pressed }),
        );
    }
}

/// The default patch at 120 BPM, loaded and shown, not yet playing.
fn stopped() -> (PlaybackRuntime, NativeRunner, FakeHost, Instant) {
    let mut payload: Value = crate::pi_default_config();
    payload["runtimeConfig"]["transport"]["bpm"] = json!(120);
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_config_payload(payload).unwrap();
    runner.skip_startup_splash();
    let now = Instant::now();
    runner.test_set_display_time(now);
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = FakeHost {
        clock: Some(now),
        ..FakeHost::default()
    };
    let startup = runner.messages_with_snapshot().unwrap();
    runtime
        .dispatch_runner_messages(startup, &mut runner, &mut host)
        .unwrap();
    assert_eq!(
        host.tempo_anchors,
        [(TempoAnchor::Tempo { bpm: 120.0 }, None)],
        "the startup engine gets the patch tempo"
    );
    host.tempo_anchors.clear();
    (runtime, runner, host, now)
}

/// Plays `duration` in 8 ms loop turns, as the board loop does, with the runner's and the host's
/// clocks along.
fn play_for(
    runtime: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    host: &mut FakeHost,
    now: &mut Instant,
    duration: Duration,
) {
    let turn = Duration::from_millis(8);
    for _ in 0..duration.as_millis() / turn.as_millis() {
        *now += turn;
        runner.test_set_display_time(*now);
        host.clock = Some(*now);
        runtime.advance_duration(turn, runner, host).unwrap();
    }
}

/// A tempo anchor sent outside a pulse, as a BPM edit's retime is, goes out unstamped even right
/// after stamped pulses: the engine places it on the block it arrives in, never on an earlier
/// pulse's time.
#[test]
fn a_retime_sent_outside_a_pulse_is_never_stamped_with_an_earlier_pulse() {
    let (mut runtime, mut runner, mut host, mut now) = stopped();
    press_play(&mut runtime, &mut runner, &mut host);
    play_for(&mut runtime, &mut runner, &mut host, &mut now, PULSE * 30);
    assert!(
        host.tempo_anchors.iter().all(|(_, at)| at.is_some()),
        "{:?}",
        host.tempo_anchors
    );
    host.tempo_anchors.clear();

    assert!(runner.menu.focus_item_key("transport.bpm"));
    input(
        &mut runtime,
        &mut runner,
        &mut host,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    input(
        &mut runtime,
        &mut runner,
        &mut host,
        json!({ "type": "encoder_turn", "delta": 10, "id": "main" }),
    );
    let bpm = runner.transport.bpm;
    assert!(bpm > 120.0);
    assert_eq!(
        host.tempo_anchors,
        [(TempoAnchor::Tempo { bpm }, None)],
        "the edit's retime"
    );
}

/// A short BPM LFO retimes between pulses as well as on them; a retime on a pulse is stamped with
/// that pulse and one between pulses is not stamped at all, so no anchor is ever stamped earlier
/// than one sent before it.
#[test]
fn bpm_lfo_retimes_are_stamped_with_their_own_pulse_or_not_at_all() {
    let (mut runtime, mut runner, mut host, mut now) = stopped();
    super::tempo_lfo::lfo_on(&mut runner, "transport.bpm", "1/16", 50);
    press_play(&mut runtime, &mut runner, &mut host);
    play_for(&mut runtime, &mut runner, &mut host, &mut now, PULSE * 120);
    let retimes = host
        .tempo_anchors
        .iter()
        .filter(|(anchor, _)| matches!(anchor, TempoAnchor::Tempo { .. }))
        .count();
    assert!(retimes > 12, "{:?}", host.tempo_anchors);
    assert!(
        host.tempo_anchors.iter().any(|(_, at)| at.is_none()),
        "some retimes go out between pulses"
    );
    let mut latest = None;
    for (anchor, at) in &host.tempo_anchors {
        if let Some(at) = at {
            assert!(
                latest <= Some(*at),
                "{anchor:?} stamped before an earlier anchor"
            );
            latest = Some(*at);
        }
    }
}

fn take_anchors(host: &mut FakeHost) -> Vec<(TempoAnchor, Option<Instant>)> {
    std::mem::take(&mut host.tempo_anchors)
}

/// The whole user flow, as the host's engine clock hears it: Start snaps it to pulse 0, every
/// bar follows, Pause and Continue snap it to the pulse playing on, a BPM edit retimes it, a
/// patch load snaps it at the loaded tempo, and after a Panic the next bar still follows.
#[test]
fn a_played_patch_anchors_the_engine_clock_through_every_transport_move() {
    let (mut runtime, mut runner, mut host, mut now) = stopped();
    let close = |at: Instant, expected: Instant| {
        let off = at.max(expected) - at.min(expected);
        assert!(off < Duration::from_millis(1), "{off:?} off");
    };

    press_play(&mut runtime, &mut runner, &mut host);
    let [(start, Some(start_at))] = take_anchors(&mut host)[..] else {
        panic!("Start sends one stamped anchor");
    };
    assert_eq!(
        start,
        TempoAnchor::Snap {
            bpm: 120.0,
            pulse: 0
        }
    );

    play_for(&mut runtime, &mut runner, &mut host, &mut now, PULSE * 100);
    let [(bar, Some(bar_at))] = take_anchors(&mut host)[..] else {
        panic!("one stamped anchor in the first bar and a bit");
    };
    assert_eq!(
        bar,
        TempoAnchor::Follow {
            bpm: 120.0,
            pulse: 96
        }
    );
    close(bar_at, start_at + PULSE * 96);

    press_play(&mut runtime, &mut runner, &mut host);
    play_for(&mut runtime, &mut runner, &mut host, &mut now, PULSE * 10);
    let paused_on = runner.transport.current_ppqn_pulse;
    press_play(&mut runtime, &mut runner, &mut host);
    play_for(&mut runtime, &mut runner, &mut host, &mut now, PULSE * 3);
    let [(resumed, Some(resumed_at)), ..] = take_anchors(&mut host)[..] else {
        panic!("Continue sends a stamped anchor");
    };
    assert_eq!(
        resumed,
        TempoAnchor::Snap {
            bpm: 120.0,
            pulse: paused_on + 1
        }
    );
    assert!(resumed_at > bar_at);

    assert!(runner.menu.focus_item_key("transport.bpm"));
    input(
        &mut runtime,
        &mut runner,
        &mut host,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    input(
        &mut runtime,
        &mut runner,
        &mut host,
        json!({ "type": "encoder_turn", "delta": 10, "id": "main" }),
    );
    input(
        &mut runtime,
        &mut runner,
        &mut host,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    let bpm = runner.transport.bpm;
    assert_eq!(
        take_anchors(&mut host),
        [(TempoAnchor::Tempo { bpm }, None)]
    );

    let mut payload = runner.config_payload();
    payload["runtimeConfig"]["transport"]["bpm"] = json!(100);
    let before_load = runner.transport.current_ppqn_pulse;
    runner.apply_config_payload(payload).unwrap();
    play_for(&mut runtime, &mut runner, &mut host, &mut now, PULSE * 2);
    let loaded_on = runner.transport.current_ppqn_pulse;
    let anchors = take_anchors(&mut host);
    let [(loaded, Some(_)), ..] = anchors[..] else {
        panic!("the load snaps on its next pulse: {anchors:?}");
    };
    let TempoAnchor::Snap { bpm, pulse } = loaded else {
        panic!("{loaded:?}");
    };
    assert_eq!((bpm, pulse), (100.0, before_load + 1));

    runtime.panic(&mut host).unwrap();
    let next_bar = (loaded_on / 96 + 1) * 96;
    play_for(&mut runtime, &mut runner, &mut host, &mut now, PULSE * 130);
    let follows = take_anchors(&mut host)
        .into_iter()
        .filter(|(anchor, at)| at.is_some() && matches!(anchor, TempoAnchor::Follow { .. }))
        .map(|(anchor, _)| anchor)
        .collect::<Vec<_>>();
    assert_eq!(
        follows.first(),
        Some(&TempoAnchor::Follow {
            bpm: 100.0,
            pulse: next_bar
        })
    );
}

/// A preset loaded at a new tempo while a note-mode bus Delay plays sends the engine the new
/// tempo, unstamped, before the audio config that brings the Delay in, so the Delay lands on the
/// new tempo's time at once; the snap on the next pulse keeps that tempo.
#[test]
fn a_preset_load_at_a_new_tempo_reaches_the_engine_before_its_audio_config() {
    let (mut runtime, mut runner, mut host, mut now) = stopped();
    press_play(&mut runtime, &mut runner, &mut host);
    play_for(&mut runtime, &mut runner, &mut host, &mut now, PULSE * 10);
    host.tempo_anchors.clear();
    host.audio_config_at.clear();
    let mut patch = portable_patch_payload_for_save(&runner.config_payload()).unwrap();
    patch["runtimeConfig"]["transport"]["bpm"] = json!(90);
    patch["runtimeConfig"]["mixer"]["buses"][0]["slot1"] = json!({
        "type": "delay",
        "delay": { "timeMode": 1, "timeNote": 7, "timeMs": 250, "feedback": 0.35, "mixPct": 35 }
    });

    runtime
        .dispatch_host_message(
            HostMessage::RuntimeResult {
                result: crate::RuntimeStoreResult::LoadPresetResult {
                    name: "Slower".into(),
                    payload: Some(patch),
                },
            },
            &mut runner,
            &mut host,
        )
        .unwrap();
    play_for(&mut runtime, &mut runner, &mut host, &mut now, PULSE * 3);

    let anchors = take_anchors(&mut host);
    assert_eq!(
        anchors.first(),
        Some(&(TempoAnchor::Tempo { bpm: 90.0 }, None)),
        "{anchors:?}"
    );
    assert!(
        host.audio_config_at.first().is_some_and(|sent| *sent >= 1),
        "the tempo goes before the config: {:?}",
        host.audio_config_at
    );
    assert!(anchors.iter().all(|(anchor, _)| match anchor {
        TempoAnchor::Tempo { bpm }
        | TempoAnchor::Snap { bpm, .. }
        | TempoAnchor::Follow { bpm, .. } => *bpm == 90.0,
    }));
}
