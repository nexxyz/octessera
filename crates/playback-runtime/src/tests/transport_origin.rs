use super::support::{set_runtime_playing, FakeHost, FakeRunner};
use crate::{
    CoreRunner, HostMessage, MusicalEvent, NativeRunner, NativeRunnerConfig, PlaybackRuntime,
    RunnerMessage, RuntimeConfig, RuntimePlatformRequest, RuntimeStatus, RuntimeStatusState,
    RuntimeTransportState, SyncSource,
};

fn status(transport: RuntimeTransportState, pulse: u64, source: SyncSource) -> RunnerMessage {
    RunnerMessage::RuntimeStatus {
        status: RuntimeStatus {
            state: match transport {
                RuntimeTransportState::Playing => RuntimeStatusState::Running,
                RuntimeTransportState::Paused => RuntimeStatusState::Paused,
                RuntimeTransportState::Stopped => RuntimeStatusState::Idle,
            },
            transport,
            current_ppqn_pulse: pulse,
            pending_resync: false,
            sync_source: source,
            message: None,
            error: None,
        },
    }
}

fn pulse_steps(messages: &[HostMessage]) -> usize {
    messages
        .iter()
        .filter(|message| matches!(message, HostMessage::TransportPulseStep { pulses, .. } if *pulses > 0))
        .count()
}

fn summed_internal_pulses(messages: &[HostMessage]) -> u64 {
    messages
        .iter()
        .filter_map(|message| match message {
            HostMessage::TransportPulseStep {
                pulses,
                source: SyncSource::Internal,
                ..
            } => Some(u64::from(*pulses)),
            _ => None,
        })
        .sum()
}

#[test]
fn stop_and_origin_start_reset_fractional_remainder_but_pause_continue_preserves_it() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        midi_out_enabled: false,
        ..RuntimeConfig::default()
    });
    let mut runner = FakeRunner::default();
    let mut host = FakeHost::default();
    set_runtime_playing(&mut runtime, &mut host);

    runtime
        .advance_duration(std::time::Duration::from_millis(11), &mut runner, &mut host)
        .unwrap();
    runtime
        .dispatch_host_message(HostMessage::TransportStop, &mut runner, &mut host)
        .unwrap();
    set_runtime_playing(&mut runtime, &mut host);
    runtime
        .advance_duration(std::time::Duration::from_millis(11), &mut runner, &mut host)
        .unwrap();
    assert_eq!(pulse_steps(&runner.seen), 0);

    runtime
        .ingest_runner_messages(
            vec![status(
                RuntimeTransportState::Paused,
                0,
                SyncSource::Internal,
            )],
            &mut host,
        )
        .unwrap();
    runtime
        .ingest_runner_messages(
            vec![status(
                RuntimeTransportState::Playing,
                0,
                SyncSource::Internal,
            )],
            &mut host,
        )
        .unwrap();
    runtime
        .advance_duration(std::time::Duration::from_millis(11), &mut runner, &mut host)
        .unwrap();
    assert_eq!(pulse_steps(&runner.seen), 1);
}

#[test]
fn external_resync_ppqn_regression_resets_fractional_remainder() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        midi_out_enabled: false,
        ..RuntimeConfig::default()
    });
    let mut runner = FakeRunner::default();
    let mut host = FakeHost::default();
    runtime
        .ingest_runner_messages(
            vec![status(
                RuntimeTransportState::Playing,
                95,
                SyncSource::Internal,
            )],
            &mut host,
        )
        .unwrap();
    runtime
        .advance_duration(std::time::Duration::from_millis(11), &mut runner, &mut host)
        .unwrap();
    runtime
        .ingest_runner_messages(
            vec![status(
                RuntimeTransportState::Playing,
                0,
                SyncSource::External,
            )],
            &mut host,
        )
        .unwrap();
    runtime
        .ingest_runner_messages(
            vec![status(
                RuntimeTransportState::Playing,
                0,
                SyncSource::Internal,
            )],
            &mut host,
        )
        .unwrap();
    runtime
        .advance_duration(std::time::Duration::from_millis(11), &mut runner, &mut host)
        .unwrap();

    assert!(runner.seen.iter().all(|message| !matches!(
        message,
        HostMessage::TransportPulseStep { pulses, .. } if *pulses > 0
    )));
}

#[test]
fn explicit_midi_start_resets_fractional_remainder_without_clearing_duration_queue() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        midi_out_enabled: true,
        ..RuntimeConfig::default()
    });
    let mut runner = FakeRunner::default();
    let mut host = FakeHost::default();
    set_runtime_playing(&mut runtime, &mut host);
    runtime.advance(21, &mut runner, &mut host).unwrap();
    let pulse_count_before_start = pulse_steps(&runner.seen);
    runtime
        .advance_duration(std::time::Duration::from_millis(11), &mut runner, &mut host)
        .unwrap();
    runtime
        .dispatch_host_message(HostMessage::MidiRealtimeStart, &mut runner, &mut host)
        .unwrap();
    runtime
        .advance_duration(std::time::Duration::from_millis(11), &mut runner, &mut host)
        .unwrap();

    assert_eq!(pulse_steps(&runner.seen), pulse_count_before_start);
    assert!(runtime.has_scheduled_midi());
}

#[test]
fn fragmented_internal_clock_does_not_drift_over_ten_minutes() {
    let config = RuntimeConfig {
        bpm: 120.0,
        midi_out_enabled: false,
        ..RuntimeConfig::default()
    };
    let expected_duration = std::time::Duration::from_secs(10 * 60);
    let expected_pulses =
        (config.bpm * crate::runtime::PPQN * expected_duration.as_secs_f64() / 60.0) as u64;
    let mut runtime = PlaybackRuntime::new(config);
    let mut runner = FakeRunner::default();
    let mut host = FakeHost::default();
    set_runtime_playing(&mut runtime, &mut host);

    let chunks = [
        std::time::Duration::from_micros(8_900),
        std::time::Duration::from_micros(8_700),
        std::time::Duration::from_micros(8_500),
        std::time::Duration::from_micros(8_300),
        std::time::Duration::from_micros(8_100),
    ];
    let mut elapsed = std::time::Duration::ZERO;
    let mut chunk_index = 0;
    while elapsed < expected_duration {
        let remaining = expected_duration - elapsed;
        let candidate = chunks[chunk_index % chunks.len()];
        let chunk = if candidate < remaining {
            candidate
        } else {
            remaining
        };
        runtime
            .advance_duration(chunk, &mut runner, &mut host)
            .unwrap();
        elapsed += chunk;
        chunk_index += 1;
    }

    assert_eq!(elapsed, expected_duration);
    assert_eq!(summed_internal_pulses(&runner.seen), expected_pulses);
}

#[test]
fn set_config_changes_rate_without_discarding_internal_phase() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        bpm: 93.5,
        midi_out_enabled: false,
        ..RuntimeConfig::default()
    });
    let mut runner = FakeRunner::default();
    let mut host = FakeHost::default();
    set_runtime_playing(&mut runtime, &mut host);

    runtime
        .advance_duration(
            std::time::Duration::from_millis(137),
            &mut runner,
            &mut host,
        )
        .unwrap();
    runtime.set_config(RuntimeConfig {
        bpm: 120.0,
        midi_out_enabled: false,
        ..RuntimeConfig::default()
    });
    runtime
        .advance_duration(
            std::time::Duration::from_millis(2_301),
            &mut runner,
            &mut host,
        )
        .unwrap();
    assert_eq!(summed_internal_pulses(&runner.seen), 115);

    runtime
        .advance_duration(std::time::Duration::from_millis(10), &mut runner, &mut host)
        .unwrap();
    assert_eq!(summed_internal_pulses(&runner.seen), 116);
}

#[test]
fn external_sync_does_not_advance_internal_phase() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        sync_source: SyncSource::External,
        midi_out_enabled: false,
        ..RuntimeConfig::default()
    });
    let mut runner = FakeRunner::default();
    let mut host = FakeHost::default();
    runtime
        .ingest_runner_messages(
            vec![status(
                RuntimeTransportState::Playing,
                0,
                SyncSource::External,
            )],
            &mut host,
        )
        .unwrap();
    runtime
        .advance_duration(std::time::Duration::from_secs(1), &mut runner, &mut host)
        .unwrap();
    assert_eq!(summed_internal_pulses(&runner.seen), 0);

    runtime.set_config(RuntimeConfig {
        sync_source: SyncSource::Internal,
        midi_out_enabled: false,
        ..RuntimeConfig::default()
    });
    runtime
        .advance_duration(std::time::Duration::from_millis(11), &mut runner, &mut host)
        .unwrap();
    assert_eq!(summed_internal_pulses(&runner.seen), 0);
}

struct RecordingNativeRunner {
    inner: NativeRunner,
    pulses: u64,
}

impl CoreRunner for RecordingNativeRunner {
    fn send(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
        if let HostMessage::TransportPulseStep { pulses, .. } = message {
            self.pulses += u64::from(pulses);
        }
        self.inner.send(message)
    }

    fn register_platform_request(&mut self, request: &RuntimePlatformRequest) {
        self.inner.register_platform_request(request);
    }

    fn send_system_store_result(
        &mut self,
        message: HostMessage,
    ) -> Result<(Vec<RunnerMessage>, Option<crate::RuntimeStoreResult>), String> {
        <NativeRunner as CoreRunner>::send_system_store_result(&mut self.inner, message)
    }
}

fn run_native_partition(interval_ms: u64) -> (u64, Vec<MusicalEvent>) {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        bpm: 120.0,
        midi_out_enabled: false,
        ..RuntimeConfig::default()
    });
    let inner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut runner = RecordingNativeRunner { inner, pulses: 0 };
    let mut host = FakeHost::default();
    runtime
        .dispatch_host_message(
            HostMessage::DeviceInput {
                input: serde_json::json!({ "type": "button_s", "pressed": true }),
                request_snapshot: Some(true),
            },
            &mut runner,
            &mut host,
        )
        .unwrap();
    for _ in 0..(6_000 / interval_ms) {
        runtime
            .advance_duration(
                std::time::Duration::from_millis(interval_ms),
                &mut runner,
                &mut host,
            )
            .unwrap();
    }
    (runner.pulses, host.musical_events)
}

#[test]
fn six_second_native_runner_matrix_has_equal_pulses_and_event_sequences() {
    let intervals = [2, 4, 6, 8, 10, 12];
    let results = intervals
        .into_iter()
        .map(run_native_partition)
        .collect::<Vec<_>>();
    let expected_events = &results[0].1;

    assert_eq!(results.len(), 6);
    assert!(!expected_events.is_empty());
    assert!(results.iter().all(|(pulses, _)| *pulses == 288));
    assert!(results.iter().all(|(_, events)| events == expected_events));
}

#[test]
fn midi_start_and_continue_go_out_with_the_next_clock_of_the_clock_out_grid() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        bpm: 120.0,
        sync_source: SyncSource::Internal,
        midi_clock_out_enabled: true,
        midi_out_enabled: true,
        midi_out_internal_channels: u16::MAX,
        midi_echo_guard: true,
    });
    let mut host = FakeHost::default();
    let mut ingest = |runtime: &mut PlaybackRuntime, transport| {
        runtime
            .ingest_runner_messages(vec![status(transport, 0, SyncSource::Internal)], &mut host)
            .unwrap();
        std::mem::take(&mut host.midi_messages)
    };
    ingest(&mut runtime, RuntimeTransportState::Stopped);

    assert_eq!(
        ingest(&mut runtime, RuntimeTransportState::Playing),
        vec![vec![0xFA], vec![0xF8]]
    );
    ingest(&mut runtime, RuntimeTransportState::Paused);
    assert_eq!(
        ingest(&mut runtime, RuntimeTransportState::Playing),
        vec![vec![0xFB], vec![0xF8]]
    );
}

/// A runner whose short LFOs want a step between two clock pulses.
#[derive(Default)]
struct SubPulseRunner {
    inner: FakeRunner,
    due: bool,
}

impl CoreRunner for SubPulseRunner {
    fn send(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
        self.due = false;
        self.inner.send(message)
    }

    fn send_system_store_result(
        &mut self,
        message: HostMessage,
    ) -> Result<(Vec<RunnerMessage>, Option<crate::RuntimeStoreResult>), String> {
        self.inner.send_system_store_result(message)
    }

    fn lfo_sub_pulse_due(&self) -> bool {
        self.due
    }
}

#[test]
fn a_due_lfo_sub_pulse_gets_a_pulse_free_step_between_internal_pulses() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = FakeHost::default();
    set_runtime_playing(&mut runtime, &mut host);
    let mut runner = SubPulseRunner::default();
    let quarter_pulse = std::time::Duration::from_secs_f64(60.0 / 120.0 / 24.0 / 4.0);

    runtime
        .advance_duration(quarter_pulse, &mut runner, &mut host)
        .unwrap();
    assert!(runner.inner.seen.is_empty(), "nothing is due yet");

    runner.due = true;
    runtime
        .advance_duration(quarter_pulse, &mut runner, &mut host)
        .unwrap();
    assert!(matches!(
        runner.inner.seen.as_slice(),
        [HostMessage::TransportPulseStep {
            pulses: 0,
            request_snapshot: Some(false),
            ..
        }]
    ));
}
