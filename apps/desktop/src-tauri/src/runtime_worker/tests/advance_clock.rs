use super::super::commands::restart_advance_clock_on_play_change;
use super::super::{advance_runtime_clock, desktop_native_runner_config, dispatch_due_runner_tick};
use super::worker_loop::arp_keys_patch;
use super::WorkerTestHost;
use playback_runtime::{
    HostMessage, MusicalEvent, NativeRunner, NativeRunnerConfig, PlaybackRuntime, RunnerMessage,
    RuntimeConfig, RuntimeStatus, RuntimeStatusState, RuntimeTransportState, SyncSource,
};
use std::time::{Duration, Instant};

fn transport_status(transport: RuntimeTransportState) -> RunnerMessage {
    RunnerMessage::RuntimeStatus {
        status: RuntimeStatus {
            state: match transport {
                RuntimeTransportState::Playing => RuntimeStatusState::Running,
                RuntimeTransportState::Paused => RuntimeStatusState::Paused,
                RuntimeTransportState::Stopped => RuntimeStatusState::Idle,
            },
            transport,
            current_ppqn_pulse: 7,
            pending_resync: false,
            sync_source: SyncSource::Internal,
            message: None,
            error: None,
        },
    }
}

/// A One-Shot MIDI note sounding at Pause, or played while stopped, ends after its Gate while
/// the transport rests, and the worker's clock advance leaves the transport where it was.
#[test]
fn a_resting_transport_still_ends_a_one_shot_midi_note_after_its_gate() {
    for rest in [
        RuntimeTransportState::Paused,
        RuntimeTransportState::Stopped,
    ] {
        let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
        let mut host = WorkerTestHost::default();
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        let note_on = RunnerMessage::MidiEvents {
            events: vec![MusicalEvent::NoteOn {
                channel: 0,
                note: 60,
                velocity: 100,
                duration_ms: Some(100),
            }],
        };
        let sequence = if rest == RuntimeTransportState::Paused {
            vec![
                transport_status(RuntimeTransportState::Playing),
                note_on,
                transport_status(rest.clone()),
            ]
        } else {
            vec![transport_status(rest.clone()), note_on]
        };
        playback
            .ingest_runner_messages(sequence, &mut host)
            .unwrap();
        let start = Instant::now();
        let mut last_advance_at = start;
        let is_note_off = |bytes: &Vec<u8>| bytes[..] == [0x80, 60, 64];

        advance_runtime_clock(
            &mut playback,
            &mut runner,
            &mut host,
            &mut last_advance_at,
            start,
            start + Duration::from_millis(50),
        )
        .unwrap();
        assert!(!host.midi_messages.iter().any(is_note_off), "{rest:?}");
        advance_runtime_clock(
            &mut playback,
            &mut runner,
            &mut host,
            &mut last_advance_at,
            start,
            start + Duration::from_millis(120),
        )
        .unwrap();

        assert!(
            host.midi_messages.iter().any(is_note_off),
            "{rest:?}: {:?}",
            host.midi_messages
        );
        let status = playback.last_status().unwrap();
        assert_eq!(status.transport, rest);
        assert_eq!(status.current_ppqn_pulse, 7);
    }
}

/// Commands arriving every 2 ms while the transport rests, as from an XY drag, an encoder or
/// presentation metrics, leave the worker's advance clock running, so a One-Shot MIDI note
/// sounding at Pause still ends after its Gate.
#[test]
fn commands_at_rest_do_not_hold_back_a_one_shot_midi_end() {
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = WorkerTestHost::default();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let sequence = vec![
        transport_status(RuntimeTransportState::Playing),
        RunnerMessage::MidiEvents {
            events: vec![MusicalEvent::NoteOn {
                channel: 0,
                note: 60,
                velocity: 100,
                duration_ms: Some(100),
            }],
        },
        transport_status(RuntimeTransportState::Paused),
    ];
    playback
        .ingest_runner_messages(sequence, &mut host)
        .unwrap();
    let start = Instant::now();
    let mut last_advance_at = start;

    for tick in 1..=100_u64 {
        let command_at = start + Duration::from_millis(tick * 2);
        restart_advance_clock_on_play_change(&mut last_advance_at, false, false, command_at);
        advance_runtime_clock(
            &mut playback,
            &mut runner,
            &mut host,
            &mut last_advance_at,
            start,
            command_at + Duration::from_micros(50),
        )
        .unwrap();
    }

    assert!(
        host.midi_messages
            .iter()
            .any(|bytes| bytes[..] == [0x80, 60, 64]),
        "{:?}",
        host.midi_messages
    );
}

/// Resume restarts the advance clock, so the time spent paused never reaches the playing clock.
#[test]
fn a_play_state_change_restarts_the_advance_clock() {
    let start = Instant::now();
    let resumed_at = start + Duration::from_secs(5);
    let mut last_advance_at = start;
    restart_advance_clock_on_play_change(&mut last_advance_at, false, true, resumed_at);
    assert_eq!(last_advance_at, resumed_at);
    restart_advance_clock_on_play_change(
        &mut last_advance_at,
        true,
        true,
        resumed_at + Duration::from_secs(1),
    );
    assert_eq!(last_advance_at, resumed_at);
}

/// A key held on a stopped Arp turns at its next sixteenth on the worker's own runner tick, and
/// not a moment before: the stopped worker ticks the runner on the Arp's deadline.
#[test]
fn a_stopped_worker_ticks_the_runner_at_the_arp_turn() {
    let config = arp_keys_patch();
    let sixteenth = Duration::from_secs_f64(
        15.0 / config["runtimeConfig"]["transport"]["bpm"]
            .as_f64()
            .unwrap(),
    );
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = WorkerTestHost::default();
    let mut runner = NativeRunner::new(desktop_native_runner_config()).unwrap();
    runner.apply_config_payload(config).unwrap();
    runner.skip_startup_splash();
    let start = Instant::now();
    runner.test_set_display_time(start);
    playback
        .dispatch(
            playback_runtime::RuntimeDispatchInput::HostMessage(HostMessage::DeviceInput {
                input: playback_runtime::scenario::grid(3, 3, true),
                request_snapshot: None,
            }),
            &mut runner,
            &mut host,
        )
        .unwrap();
    assert_eq!(host.note_ons.len(), 1, "the press plays the first turn");
    let mut last_tick_at = start;

    for (now, turns) in [
        (start + sixteenth - Duration::from_millis(1), 1),
        (start + sixteenth, 2),
        (start + sixteenth * 2, 3),
    ] {
        runner.test_set_display_time(now);
        dispatch_due_runner_tick(
            &mut playback,
            &mut runner,
            &mut host,
            &mut last_tick_at,
            now,
        )
        .unwrap();
        assert_eq!(host.note_ons.len(), turns, "{:?}", now - start);
    }
    assert!(host.note_ons.iter().all(|note| *note == host.note_ons[0]));
}
