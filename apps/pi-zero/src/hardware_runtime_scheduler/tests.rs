use super::*;
use playback_runtime::{
    CoreRunner, HostAdapter, MusicalEvent, RunnerMessage, RuntimeAdapterError, RuntimeAudioCommand,
    RuntimePlatformRequest, RuntimeStoreResult,
};
use serde_json::json;

#[derive(Default)]
struct TestHost {
    midi_messages: Vec<Vec<u8>>,
}

#[derive(Default)]
struct TestRunner;

impl CoreRunner for TestRunner {
    fn send(&mut self, _message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
        Ok(Vec::new())
    }

    fn send_system_store_result(
        &mut self,
        _message: HostMessage,
    ) -> Result<(Vec<RunnerMessage>, Option<RuntimeStoreResult>), String> {
        Err("System store result not supported by fake runner".into())
    }
}

impl HostAdapter for TestHost {
    fn handle_tempo_anchor(
        &mut self,
        _anchor: &playback_runtime::TempoAnchor,
        _at: Option<std::time::Instant>,
    ) -> Result<(), playback_runtime::RuntimeAdapterError> {
        Ok(())
    }

    fn handle_musical_event(
        &mut self,
        _event: &MusicalEvent,
        _at: Option<std::time::Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        Ok(())
    }

    fn handle_platform_effect(
        &mut self,
        _request: &RuntimePlatformRequest,
    ) -> Result<Vec<HostMessage>, RuntimeAdapterError> {
        Ok(Vec::new())
    }

    fn handle_audio_command(
        &mut self,
        _command: &RuntimeAudioCommand,
    ) -> Result<(), RuntimeAdapterError> {
        Ok(())
    }

    fn handle_midi_message(
        &mut self,
        bytes: &[u8],
        _at: Option<std::time::Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        self.midi_messages.push(bytes.to_vec());
        Ok(())
    }

    fn silence_internal_audio(&mut self) -> Result<(), RuntimeAdapterError> {
        Ok(())
    }

    fn panic_external_midi(&mut self) -> Result<(), RuntimeAdapterError> {
        Ok(())
    }
}

fn playing_playback() -> (PlaybackRuntime, NativeRunner, TestHost) {
    let mut playback = PlaybackRuntime::new(playback_runtime::RuntimeConfig::default());
    let mut runner = NativeRunner::new(playback_runtime::NativeRunnerConfig::default())
        .expect("native runner should initialize");
    runner.skip_startup_splash();
    let mut host = TestHost::default();
    playback
        .dispatch_host_message(
            HostMessage::DeviceInput {
                input: json!({"type": "button_s", "pressed": true}),
                request_snapshot: Some(true),
            },
            &mut runner,
            &mut host,
        )
        .expect("start should dispatch");
    (playback, runner, host)
}

fn snapshot_playback() -> (PlaybackRuntime, NativeRunner, TestHost) {
    let mut playback = PlaybackRuntime::new(playback_runtime::RuntimeConfig::default());
    let mut runner = NativeRunner::new(playback_runtime::NativeRunnerConfig::default())
        .expect("native runner should initialize");
    let mut host = TestHost::default();
    playback
        .dispatch_host_message(
            HostMessage::DeviceInput {
                input: json!({"type": "other"}),
                request_snapshot: None,
            },
            &mut runner,
            &mut host,
        )
        .expect("snapshot input should dispatch");
    (playback, runner, host)
}

#[test]
fn first_playing_tick_counts_from_the_playback_start() {
    let before_start = Instant::now();
    let (playback, _runner, _host) = playing_playback();
    let origin = playback
        .clock_origin()
        .expect("start should anchor the clock");
    let mut scheduler =
        HardwareRuntimeScheduler::new(before_start, playback.last_snapshot_revision());

    assert!(scheduler
        .next_runtime_advance(origin + Duration::from_millis(5), &playback, None)
        .is_none());
    let advance = scheduler
        .next_runtime_advance(origin + PLAYBACK_TICK, &playback, None)
        .expect("the first tick should be due one tick after the start");

    assert_eq!(advance.elapsed, PLAYBACK_TICK);
}

#[test]
fn stopped_runtime_uses_fifty_millisecond_maintenance() {
    let now = Instant::now();
    let mut scheduler = HardwareRuntimeScheduler::new(now, 0);
    let playback = PlaybackRuntime::new(playback_runtime::RuntimeConfig::default());

    assert!(scheduler
        .next_runtime_advance(
            now + MAINTENANCE_TICK - Duration::from_nanos(1),
            &playback,
            None,
        )
        .is_none());
    assert_eq!(
        scheduler
            .next_runtime_advance(now + MAINTENANCE_TICK, &playback, None)
            .expect("maintenance should be due")
            .elapsed,
        MAINTENANCE_TICK
    );
}

#[test]
fn display_snapshot_request_uses_configured_sync_source() {
    let scheduler = HardwareRuntimeScheduler::new(Instant::now(), 0);
    let playback = PlaybackRuntime::new(playback_runtime::RuntimeConfig {
        sync_source: SyncSource::External,
        ..playback_runtime::RuntimeConfig::default()
    });
    let HostMessage::TransportPulseStep {
        pulses,
        source,
        request_snapshot,
        ..
    } = scheduler.display_snapshot_message(&playback)
    else {
        panic!("expected transport pulse snapshot request");
    };
    assert_eq!(pulses, 0);
    assert_eq!(source, SyncSource::External);
    assert_eq!(request_snapshot, Some(true));
}

#[test]
fn rejected_display_request_keeps_a_bounded_retry_deadline() {
    let now = Instant::now();
    let mut scheduler = HardwareRuntimeScheduler::new(now, 0);
    let runner = NativeRunner::new(playback_runtime::NativeRunnerConfig::default()).unwrap();
    let playback = PlaybackRuntime::new(playback_runtime::RuntimeConfig::default());
    let deadline = runner
        .next_timed_display_snapshot_deadline_after(Some(now))
        .expect("startup display should have a timed deadline");

    assert!(
        scheduler
            .display_snapshot_due(deadline, &runner, &playback)
            .one_shot
    );
    scheduler.record_snapshot_attempt(
        deadline,
        DisplaySnapshotDue {
            one_shot: true,
            continuous: false,
        },
        0,
        0,
    );
    assert!(!scheduler
        .display_snapshot_due(deadline, &runner, &playback)
        .any());
    assert!(
        scheduler
            .display_snapshot_due(deadline + SNAPSHOT_RETRY_DELAY, &runner, &playback)
            .one_shot
    );
}

#[cfg(test)]
mod playing_tests;

#[cfg(test)]
mod error_snapshot_tests;

#[test]
fn scheduled_midi_idle_rebases_before_a_new_eight_millisecond_tick() {
    let now = Instant::now();
    let mut playback = PlaybackRuntime::new(playback_runtime::RuntimeConfig {
        sync_source: SyncSource::External,
        midi_out_enabled: true,
        ..playback_runtime::RuntimeConfig::default()
    });
    let mut runner = TestRunner;
    let mut host = TestHost::default();
    let mut scheduler = HardwareRuntimeScheduler::new(now, 0);

    playback
        .ingest_runner_messages(
            vec![RunnerMessage::MidiEvents {
                events: vec![MusicalEvent::NoteOn {
                    channel: 1,
                    note: 64,
                    velocity: 90,
                    duration_ms: Some(8),
                }],
            }],
            &mut host,
        )
        .expect("initial MIDI note should be accepted");
    assert!(playback.has_scheduled_midi());
    assert!(scheduler
        .next_runtime_advance(now, &playback, None)
        .is_none());

    let first_tick_at = now + PLAYBACK_TICK;
    let first_advance = scheduler
        .next_runtime_advance(first_tick_at, &playback, None)
        .expect("scheduled MIDI should receive its first tick");
    assert_eq!(first_advance.elapsed, PLAYBACK_TICK);
    playback
        .advance_duration_with_output(first_advance.elapsed, &mut runner, &mut host)
        .expect("final scheduled note-off should flush");
    scheduler.record_runtime_advance_complete(first_tick_at, &playback, None);
    assert!(!playback.has_scheduled_midi());
    assert_eq!(
        host.midi_messages,
        vec![vec![0x91, 64, 90], vec![0x81, 64, 64]]
    );

    playback
        .ingest_runner_messages(
            vec![RunnerMessage::MidiEvents {
                events: vec![MusicalEvent::NoteOn {
                    channel: 1,
                    note: 65,
                    velocity: 91,
                    duration_ms: Some(30),
                }],
            }],
            &mut host,
        )
        .expect("new short MIDI note should be accepted");
    let idle_rebase_at = first_tick_at + Duration::from_secs(1);
    assert!(scheduler
        .next_runtime_advance(idle_rebase_at, &playback, None)
        .is_none());
    let restarted = scheduler
        .next_runtime_advance(idle_rebase_at + PLAYBACK_TICK, &playback, None)
        .expect("restarted MIDI runtime should tick after eight milliseconds");
    assert_eq!(restarted.elapsed, PLAYBACK_TICK);
    playback
        .advance_duration_with_output(restarted.elapsed, &mut runner, &mut host)
        .expect("new MIDI note should remain active");
    assert_eq!(
        host.midi_messages,
        vec![vec![0x91, 64, 90], vec![0x81, 64, 64], vec![0x91, 65, 91],]
    );

    let note_off_at = idle_rebase_at + Duration::from_millis(30);
    let note_off_advance = scheduler
        .next_runtime_advance(note_off_at, &playback, None)
        .expect("new MIDI note-off should be due");
    playback
        .advance_duration_with_output(note_off_advance.elapsed, &mut runner, &mut host)
        .expect("new MIDI note-off should flush at its due time");
    assert_eq!(
        host.midi_messages,
        vec![
            vec![0x91, 64, 90],
            vec![0x81, 64, 64],
            vec![0x91, 65, 91],
            vec![0x81, 65, 64],
        ]
    );
}

#[test]
fn scheduled_note_off_wakes_the_runtime_when_due_not_at_the_next_tick() {
    let now = Instant::now();
    let mut playback = PlaybackRuntime::new(playback_runtime::RuntimeConfig {
        sync_source: SyncSource::External,
        midi_out_enabled: true,
        ..playback_runtime::RuntimeConfig::default()
    });
    let mut runner = TestRunner;
    let mut host = TestHost::default();
    let mut scheduler = HardwareRuntimeScheduler::new(now, 0);
    playback
        .ingest_runner_messages(
            vec![RunnerMessage::MidiEvents {
                events: vec![MusicalEvent::NoteOn {
                    channel: 1,
                    note: 64,
                    velocity: 90,
                    duration_ms: Some(20),
                }],
            }],
            &mut host,
        )
        .expect("MIDI note should be accepted");
    assert!(scheduler
        .next_runtime_advance(now, &playback, None)
        .is_none());
    for tick in 1..=2 {
        let at = now + PLAYBACK_TICK * tick;
        let advance = scheduler
            .next_runtime_advance(at, &playback, None)
            .expect("tick should be due");
        playback
            .advance_duration_with_output(advance.elapsed, &mut runner, &mut host)
            .expect("tick should advance");
        scheduler.record_runtime_advance_complete(at, &playback, None);
    }
    let note_off_at = now + Duration::from_millis(20);
    let advance = scheduler
        .next_runtime_advance(note_off_at, &playback, None)
        .expect("the note-off should wake the runtime when it is due");
    playback
        .advance_duration_with_output(advance.elapsed, &mut runner, &mut host)
        .expect("note-off should flush");
    assert_eq!(host.midi_messages.last(), Some(&vec![0x81, 64, 64]));
}

#[test]
fn external_sync_keeps_runtime_event_driven() {
    let now = Instant::now();
    let mut scheduler = HardwareRuntimeScheduler::new(now, 0);
    let playback = PlaybackRuntime::new(playback_runtime::RuntimeConfig {
        sync_source: SyncSource::External,
        ..playback_runtime::RuntimeConfig::default()
    });

    let advance = scheduler
        .next_runtime_advance(now + MAINTENANCE_TICK, &playback, None)
        .expect("stopped maintenance should be due");
    assert!(!advance.request_snapshot);
    assert!(!runtime_tick_needed(&playback, None));
}

#[test]
fn snapshot_revision_stays_unpresented_until_a_scene_captures_it() {
    let now = Instant::now();
    let mut scheduler = HardwareRuntimeScheduler::new(now, 0);
    let (playback, _runner, _host) = snapshot_playback();
    let revision = playback.last_snapshot_revision();

    assert!(revision > 0);
    assert!(scheduler.snapshot_unpresented(&playback));
    scheduler.record_native_scene_capture(now, revision);
    assert!(!scheduler.snapshot_unpresented(&playback));
}

#[test]
fn unpresented_revision_does_not_spin_the_stopped_loop() {
    let now = Instant::now();
    let mut scheduler = HardwareRuntimeScheduler::new(now - Duration::from_millis(100), 0);
    let (playback, runner, _host) = snapshot_playback();
    let _ = scheduler.next_runtime_advance(now, &playback, None);
    let _ = scheduler.next_runtime_advance(now, &playback, None);
    let scene_still_in_flight = now + SNAPSHOT_TICK + Duration::from_millis(7);

    assert!(!is_playing(&playback));
    assert!(scheduler.snapshot_unpresented(&playback));
    assert!(!scheduler
        .sleep_duration(scene_still_in_flight, &playback, &runner)
        .is_zero());
}

#[test]
fn revision_observation_separates_attempt_and_acceptance_times() {
    let now = Instant::now();
    let mut scheduler = HardwareRuntimeScheduler::new(now, 1);
    let unchanged = now + Duration::from_millis(10);
    scheduler.record_snapshot_attempt(unchanged, DisplaySnapshotDue::default(), 1, 1);
    assert_eq!(scheduler.last_snapshot_attempt_at, unchanged);
    assert_eq!(scheduler.last_accepted_snapshot_at, now);

    let changed = now + Duration::from_millis(20);
    scheduler.record_snapshot_attempt(changed, DisplaySnapshotDue::default(), 1, 2);
    assert_eq!(scheduler.last_snapshot_attempt_at, changed);
    assert_eq!(scheduler.last_accepted_snapshot_at, changed);
    assert_eq!(scheduler.last_accepted_snapshot_revision, 2);
}

#[test]
fn stopped_input_keeps_native_snapshot_request_and_playing_input_suppresses_it() {
    let stopped = PlaybackRuntime::new(playback_runtime::RuntimeConfig::default());
    let message = prepare_dispatch_message(
        &stopped,
        HostMessage::DeviceInput {
            input: json!({"type": "other"}),
            request_snapshot: None,
        },
    );
    assert!(matches!(
        message,
        HostMessage::DeviceInput {
            request_snapshot: None,
            ..
        }
    ));

    let (playing, _runner, _host) = playing_playback();
    let message = prepare_dispatch_message(
        &playing,
        HostMessage::DeviceInput {
            input: json!({"type": "other"}),
            request_snapshot: None,
        },
    );
    assert!(matches!(
        message,
        HostMessage::DeviceInput {
            request_snapshot: Some(false),
            ..
        }
    ));
}

#[test]
fn scheduler_sleep_never_exceeds_eight_milliseconds() {
    let now = Instant::now();
    let scheduler = HardwareRuntimeScheduler::new(now, 0);
    let playback = PlaybackRuntime::new(playback_runtime::RuntimeConfig::default());
    let runner = NativeRunner::new(playback_runtime::NativeRunnerConfig::default()).unwrap();

    assert!(scheduler.sleep_duration(now, &playback, &runner) <= SLEEP_MAX);
}

#[cfg(test)]
mod external_tests;

#[test]
fn playing_snapshot_deadline_waits_for_the_next_eight_millisecond_tick() {
    let now = Instant::now();
    let (playback, _runner, _host) = playing_playback();
    let mut scheduler = HardwareRuntimeScheduler::new(now, playback.last_snapshot_revision());
    let mut runner = NativeRunner::new(playback_runtime::NativeRunnerConfig::default()).unwrap();
    runner.skip_startup_splash();
    runner.messages_with_snapshot().unwrap();
    assert!(scheduler
        .next_runtime_advance(now, &playback, None)
        .is_none());
    for offset in [8, 16, 24, 32] {
        assert!(scheduler
            .next_runtime_advance(now + Duration::from_millis(offset), &playback, None)
            .is_some());
    }

    assert_eq!(
        scheduler.sleep_duration(now + Duration::from_millis(33), &playback, &runner),
        Duration::from_millis(7)
    );
}
