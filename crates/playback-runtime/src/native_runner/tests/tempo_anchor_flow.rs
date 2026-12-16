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
    let mut host = FakeHost::default();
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

/// Plays `duration` in 8 ms loop turns, as the board loop does, with the runner's clock along.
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
