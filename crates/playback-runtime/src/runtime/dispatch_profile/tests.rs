use super::*;
use crate::tests::support::{canonical_oled_snapshot, FakeHost};
use crate::{
    CoreRunner, HostMessage, MusicalEvent, PlaybackRuntime, RunnerMessage, RuntimeConfig,
    RuntimeStatus, RuntimeStatusState, RuntimeTransportState, SyncSource,
};

struct PulseRunner;

impl CoreRunner for PulseRunner {
    fn send(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
        let HostMessage::TransportPulseStep {
            pulses,
            request_snapshot,
            ..
        } = message
        else {
            panic!("expected pulse step");
        };
        let mut messages = vec![RunnerMessage::MusicalEvents {
            events: vec![MusicalEvent::NoteOn {
                channel: 0,
                note: 60,
                velocity: 100,
                duration_ms: None,
            }],
        }];
        if request_snapshot == Some(true) {
            messages.push(RunnerMessage::Snapshot {
                snapshot: canonical_oled_snapshot("next"),
            });
        }
        messages.push(RunnerMessage::RuntimeStatus {
            status: playing_status(pulses as u64),
        });
        Ok(messages)
    }

    fn send_system_store_result(
        &mut self,
        _message: HostMessage,
    ) -> Result<(Vec<RunnerMessage>, Option<crate::RuntimeStoreResult>), String> {
        Ok((Vec::new(), None))
    }
}

fn playing_status(pulse: u64) -> RuntimeStatus {
    RuntimeStatus {
        state: RuntimeStatusState::Running,
        transport: RuntimeTransportState::Playing,
        current_ppqn_pulse: pulse,
        pending_resync: false,
        sync_source: SyncSource::Internal,
        message: None,
        error: None,
    }
}

#[test]
fn trace_requires_exact_opt_in() {
    assert!(!enabled(None));
    assert!(!enabled(Some("true")));
    assert!(!enabled(Some("0")));
    assert!(enabled(Some("1")));
}

#[test]
fn trace_separates_status_only_from_full_snapshot_without_changing_output() {
    let mut traced = PlaybackRuntime::new(RuntimeConfig::default());
    traced.dispatch_profile = Some(RuntimeDispatchProfile::new());
    let mut untraced = PlaybackRuntime::new(RuntimeConfig::default());
    let mut traced_host = FakeHost::default();
    let mut untraced_host = FakeHost::default();
    let initial = vec![
        RunnerMessage::Snapshot {
            snapshot: canonical_oled_snapshot("first"),
        },
        RunnerMessage::RuntimeStatus {
            status: playing_status(0),
        },
    ];
    assert_eq!(
        traced
            .ingest_runner_messages_with_output(initial.clone(), &mut traced_host)
            .unwrap(),
        untraced
            .ingest_runner_messages_with_output(initial, &mut untraced_host)
            .unwrap(),
    );
    let mut runner = PulseRunner;
    for (pulses, request_snapshot) in [(2, None), (1, Some(true))] {
        let message = HostMessage::TransportPulseStep {
            pulses,
            source: SyncSource::Internal,
            at_ppqn_pulse: Some(0),
            request_snapshot,
        };
        assert_eq!(
            traced
                .dispatch_host_message(message.clone(), &mut runner, &mut traced_host)
                .unwrap(),
            untraced
                .dispatch_host_message(message, &mut runner, &mut untraced_host)
                .unwrap(),
        );
        assert_eq!(traced.oled_frame_revision(), untraced.oled_frame_revision());
        assert_eq!(
            traced.last_snapshot_revision(),
            untraced.last_snapshot_revision()
        );
    }
    assert_eq!(traced_host.musical_events, untraced_host.musical_events);
    assert_eq!(traced_host.musical_events.len(), 2);
    assert_eq!(traced_host.midi_messages, untraced_host.midi_messages);
    let profile = traced.dispatch_profile.as_ref().unwrap();
    assert_eq!(profile.dispatches, 2);
    assert_eq!(profile.pulses, 3);
    assert_eq!(profile.max_pulses, 2);
    assert_eq!(profile.snapshot_requests, 1);
    assert_eq!(profile.snapshots_received, 1);
    assert_eq!(profile.spans[Stage::StatusRefresh as usize].n, 0);
    assert_eq!(profile.spans[Stage::SnapshotClone as usize].n, 0);
    assert_eq!(profile.spans[Stage::SemanticCompare as usize].n, 0);
    assert_eq!(profile.spans[Stage::FrameRender as usize].n, 0);
    assert_eq!(profile.spans[Stage::FullSnapshotRefresh as usize].n, 1);
}

#[cfg(feature = "profiling")]
fn playing_native_runtime() -> (PlaybackRuntime, crate::NativeRunner, FakeHost) {
    let mut runner = crate::NativeRunner::new(crate::NativeRunnerConfig::default()).unwrap();
    runner
        .apply_config_payload(crate::pi_default_config())
        .unwrap();
    runner.skip_startup_splash();
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = FakeHost::default();
    for pressed in [true, false] {
        runtime
            .dispatch_host_message(
                HostMessage::DeviceInput {
                    input: serde_json::json!({"type": "button_s", "pressed": pressed}),
                    request_snapshot: None,
                },
                &mut runner,
                &mut host,
            )
            .unwrap();
    }
    (runtime, runner, host)
}

#[cfg(feature = "profiling")]
fn dispatch_pulse_step(
    (runtime, runner, host): &mut (PlaybackRuntime, crate::NativeRunner, FakeHost),
    pulses: u32,
    request_snapshot: Option<bool>,
) {
    runtime
        .dispatch_host_message(
            HostMessage::TransportPulseStep {
                pulses,
                source: SyncSource::Internal,
                at_ppqn_pulse: None,
                request_snapshot,
            },
            runner,
            host,
        )
        .unwrap();
}

#[cfg(feature = "profiling")]
#[test]
fn pulse_stages_pair_each_variant_with_its_index_and_name() {
    use crate::pulse_stage_profile::{PulseStage, STAGE_COUNT};
    let names = PulseStage::ALL.map(PulseStage::name);
    assert_eq!(
        names,
        [
            "clock",
            "engine",
            "link",
            "arp",
            "modulation",
            "emit",
            "status",
            "other"
        ]
    );
    for (index, stage) in PulseStage::ALL.into_iter().enumerate() {
        assert_eq!(stage as usize, index, "{stage:?}");
    }
    assert_eq!(STAGE_COUNT, names.len());
}

#[cfg(feature = "profiling")]
#[test]
fn a_send_that_is_no_pulse_step_lands_whole_in_other() {
    use crate::pulse_stage_profile::{begin, finish, lap, note_pulse_events, PulseStage};
    let started = Instant::now();
    begin(started, false);
    lap(PulseStage::Link);
    note_pulse_events(5);
    lap(PulseStage::Arp);
    let ended = started + Duration::from_micros(250);
    let times = finish(ended).unwrap();
    let mut expected = [Duration::ZERO; crate::pulse_stage_profile::STAGE_COUNT];
    expected[PulseStage::Other as usize] = ended - started;
    assert_eq!(times.elapsed, expected);
    assert_eq!(times.max_pulse_events, 0);
}

#[cfg(feature = "profiling")]
#[test]
fn trace_splits_native_runner_send_into_pulse_stages() {
    use crate::pulse_stage_profile::PulseStage;
    let mut playing = playing_native_runtime();
    playing.0.dispatch_profile = Some(RuntimeDispatchProfile::new());
    for _ in 0..8 {
        dispatch_pulse_step(&mut playing, 24, None);
    }
    let profile = playing.0.dispatch_profile.as_ref().unwrap();
    let runner_send = profile.spans[Stage::Runner as usize];
    assert_eq!(runner_send.n, 8);
    let stage_total: u128 = profile.pulse_stages.iter().map(|span| span.total_us).sum();
    assert!(stage_total <= runner_send.total_us);
    assert!(profile.max_pulse_events > 0);
    let line = profile.timing_line();
    for stage in PulseStage::ALL {
        assert!(
            line.contains(&format!(" rs_{}=[n=8 ", stage.name())),
            "{line}"
        );
    }
    assert!(line.contains(&format!(" max_pulse_events={}", profile.max_pulse_events)));
    let (slowest_send, slowest) = profile.slowest_send.unwrap();
    assert_eq!(slowest_send.as_micros(), runner_send.max_us);
    assert_eq!(slowest.elapsed.iter().sum::<Duration>(), slowest_send);
    let staged: Duration = slowest.elapsed[..PulseStage::Other as usize].iter().sum();
    assert!(staged > Duration::ZERO, "{slowest:?}");
    assert!(slowest.max_pulse_events <= profile.max_pulse_events);
    assert!(
        line.contains(&format!(
            " slowest_send=[us={} clock={} ",
            slowest_send.as_micros(),
            slowest.elapsed[0].as_micros()
        )),
        "{line}"
    );
    assert!(line.ends_with(&format!(" events={}]", slowest.max_pulse_events)));
}

#[cfg(feature = "profiling")]
#[test]
fn a_pulse_free_status_step_charges_no_clock_engine_or_link_time() {
    use crate::pulse_stage_profile::PulseStage;
    let mut playing = playing_native_runtime();
    dispatch_pulse_step(&mut playing, 1, None);
    playing.0.dispatch_profile = Some(RuntimeDispatchProfile::new());
    dispatch_pulse_step(&mut playing, 0, Some(true));
    let profile = playing.0.dispatch_profile.as_ref().unwrap();
    assert!(profile.spans[Stage::Runner as usize].n >= 1);
    for stage in [PulseStage::Clock, PulseStage::Engine, PulseStage::Link] {
        assert_eq!(
            profile.pulse_stages[stage as usize].total_us, 0,
            "{stage:?}"
        );
    }
    let (_, slowest) = profile.slowest_send.unwrap();
    for stage in [PulseStage::Clock, PulseStage::Engine, PulseStage::Link] {
        assert_eq!(slowest.elapsed[stage as usize], Duration::ZERO, "{stage:?}");
    }
    let staged: Duration = slowest.elapsed[..PulseStage::Other as usize].iter().sum();
    assert!(staged > Duration::ZERO, "{slowest:?}");
}

#[cfg(not(feature = "profiling"))]
#[test]
fn production_timing_line_ends_with_full_snapshot_refresh() {
    assert_eq!(
        RuntimeDispatchProfile::new().timing_line(),
        "runtime-timing playing dispatches=0 pulses=0 max_pulses=0 snapshot_requests=0 \
         snapshots_received=0 dispatch=[n=0 avg_us=0 max_us=0] runner_send=[n=0 avg_us=0 max_us=0] \
         ingest=[n=0 avg_us=0 max_us=0] status_only_refresh=[n=0 avg_us=0 max_us=0] \
         status_clone=[n=0 avg_us=0 max_us=0] status_compare=[n=0 avg_us=0 max_us=0] \
         status_frame=[n=0 avg_us=0 max_us=0] append_presentations=[n=0 avg_us=0 max_us=0] \
         full_snapshot_refresh=[n=0 avg_us=0 max_us=0]"
    );
}
