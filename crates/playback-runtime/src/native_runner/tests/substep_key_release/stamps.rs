//! What the engine hears: a release sent between pulses, or on a later pulse, never sounds before
//! a hit of its key already sent ahead of it, so the hit cannot outlive the release.

use super::super::*;
use crate::tests::support::FakeHost;
use crate::{HostAdapter, HostMessage, PlaybackRuntime, RuntimeConfig};
use std::time::{Duration, Instant};

const MS: Duration = Duration::from_millis(1);

/// A free Keys layer stepping every 12 pulses with On Retrig 8 on a Hold synth, started through
/// the runtime on a host whose clock follows it.
fn playing_keys() -> (NativeRunner, PlaybackRuntime, FakeHost) {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.set_layer_step_rate_pulses(0, 12);
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.layers[0].link.activate.timing.retrigger_count = 8;
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        bpm: runner.transport.bpm,
        ..RuntimeConfig::default()
    });
    let mut host = FakeHost {
        clock: Some(Instant::now()),
        ..FakeHost::default()
    };
    input(
        &mut runtime,
        &mut runner,
        &mut host,
        json!({ "type": "button_s", "pressed": true }),
    );
    (runner, runtime, host)
}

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

/// Advances the runtime a millisecond at a time, the host's clock with it, until pulse `pulse`
/// went out.
fn run_until(
    runtime: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    host: &mut FakeHost,
    pulse: u64,
) {
    while runner.transport.current_ppqn_pulse < pulse {
        host.clock = host.clock.map(|now| now + MS);
        runtime.advance_duration(MS, runner, host).unwrap();
    }
}

/// When each note-on and note-off the host got sounds: at its stamp, or at once when it has none.
fn sounding_times(host: &FakeHost, sent_at: &[Instant]) -> Vec<(bool, Instant)> {
    host.musical_events
        .iter()
        .zip(&host.musical_event_at)
        .zip(sent_at)
        .filter_map(|((event, at), sent)| match event {
            MusicalEvent::NoteOn { .. } => Some((true, at.unwrap_or(*sent))),
            MusicalEvent::NoteOff { .. } => Some((false, at.unwrap_or(*sent))),
            MusicalEvent::Cc { .. } => None,
        })
        .collect()
}

/// A live key pressed after pulse 18 sends its Retrig copy at 19 1/3 with pulse 19, stamped a
/// third of a pulse after it. Let up before pulse 20, its note-off sounds no earlier than that
/// copy, so the copy does not start a note after the key-up that nothing ends.
#[test]
fn a_key_up_between_pulses_sounds_after_the_copy_already_sent() {
    let (mut runner, mut runtime, mut host) = playing_keys();
    run_until(&mut runtime, &mut runner, &mut host, 18);
    let mut sent_at = vec![host.now(); host.musical_events.len()];
    input(
        &mut runtime,
        &mut runner,
        &mut host,
        json!({ "type": "grid_press", "x": 2, "y": 3 }),
    );
    sent_at.resize(host.musical_events.len(), host.now());
    run_until(&mut runtime, &mut runner, &mut host, 19);
    sent_at.resize(host.musical_events.len(), host.now());
    input(
        &mut runtime,
        &mut runner,
        &mut host,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    );
    sent_at.resize(host.musical_events.len(), host.now());

    let times = sounding_times(&host, &sent_at);
    assert_eq!(times.iter().filter(|(on, _)| *on).count(), 2, "{times:?}");
    let last_on = times.iter().filter(|(on, _)| *on).map(|(_, at)| *at).max();
    let key_up = times.last().filter(|(on, _)| !on).map(|(_, at)| *at);
    assert!(key_up >= last_on, "{times:?}");
}

/// The same key let up and pressed again before pulse 20: its note-off waits for the copy sent
/// ahead, and the new press sounds no earlier than that note-off, so the note-off cannot cut the
/// new note as it starts and the key keeps sounding.
#[test]
fn a_press_again_after_a_moved_key_up_sounds_after_it() {
    let (mut runner, mut runtime, mut host) = playing_keys();
    run_until(&mut runtime, &mut runner, &mut host, 18);
    let mut sent_at = vec![host.now(); host.musical_events.len()];
    let tile = |kind: &str| json!({ "type": kind, "x": 2, "y": 3 });
    input(&mut runtime, &mut runner, &mut host, tile("grid_press"));
    sent_at.resize(host.musical_events.len(), host.now());
    run_until(&mut runtime, &mut runner, &mut host, 19);
    sent_at.resize(host.musical_events.len(), host.now());
    input(&mut runtime, &mut runner, &mut host, tile("grid_release"));
    input(&mut runtime, &mut runner, &mut host, tile("grid_press"));
    sent_at.resize(host.musical_events.len(), host.now());

    let times = sounding_times(&host, &sent_at);
    let (pressed, at) = *times.last().unwrap();
    assert!(pressed, "{times:?}");
    assert!(times.iter().all(|(_, earlier)| *earlier <= at), "{times:?}");
}

/// The same live key on a Hold Sampler: its release, a tile hit of velocity 0, sounds no earlier
/// than the Retrig copy sent ahead of it, so a looping sample stops at the key-up.
#[test]
fn a_sampler_key_up_between_pulses_sounds_after_the_copy_already_sent() {
    let (mut runner, mut runtime, mut host) = playing_keys();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].sample_assignments = vec![NativeSampleAssignment {
        x: 2,
        y: 3,
        sample_slot: 2,
        level: None,
        tune_semis: 0,
        tune_cents: 0,
    }];
    runner.sync_engine_runtime_config();
    run_until(&mut runtime, &mut runner, &mut host, 18);
    let mut sent_at = vec![host.now(); host.tile_hits.len()];
    let tile = |kind: &str| json!({ "type": kind, "x": 2, "y": 3 });
    input(&mut runtime, &mut runner, &mut host, tile("grid_press"));
    sent_at.resize(host.tile_hits.len(), host.now());
    run_until(&mut runtime, &mut runner, &mut host, 19);
    sent_at.resize(host.tile_hits.len(), host.now());
    input(&mut runtime, &mut runner, &mut host, tile("grid_release"));
    sent_at.resize(host.tile_hits.len(), host.now());

    let times: Vec<_> = host
        .tile_hits
        .iter()
        .zip(&host.tile_hit_at)
        .zip(&sent_at)
        .map(|((hit, at), sent)| (hit.velocity > 0, at.unwrap_or(*sent)))
        .collect();
    assert_eq!(times.iter().filter(|(on, _)| *on).count(), 2, "{times:?}");
    let last_on = times.iter().filter(|(on, _)| *on).map(|(_, at)| *at).max();
    let key_up = times.last().filter(|(on, _)| !on).map(|(_, at)| *at);
    assert!(key_up >= last_on, "{times:?}");
}
