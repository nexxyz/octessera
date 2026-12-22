//! The strict callback's RT placement qualification: it runs once before the first sample,
//! a failure or a timeout silences the stream for good, and neither allocates.
use super::tests::count_allocations_and_deallocations;
use super::{fill_callback_with_scheduler, AudioStreamHealth, CallbackSource};
use crate::audio_priority::{
    install_blocked_test_scheduling, install_test_scheduling, CallbackSchedulingHandle, CpuMask,
    InjectedSchedulingOutcomes, SchedulingFailureStage, SchedulingSyscall,
};
use crate::audio_stream_health::AudioStreamStatus;
use realtime_engine::synth::AutoStartLoads;
use rodio_engine_source::event_queue;
const LIMITS: AutoStartLoads = AutoStartLoads::RASPBERRY_LATENCY;

#[test]
fn strict_callback_qualifies_before_consuming_the_first_sample_and_only_once() {
    let guard = install_test_scheduling(InjectedSchedulingOutcomes::success_for_cpu(1));
    let (engine_tx, engine_rx) = event_queue();
    engine_tx
        .send(rodio_engine_source::EngineEvent::NoteOn {
            instrument_slot: 0,
            note: 60,
            velocity: 100,
            duration_ms: 1_000,
            at: None,
        })
        .unwrap();
    let (mut callback_source, _retirement_waiter) = CallbackSource::new(
        super::EngineSource::with_block_frames(engine_rx, 48_000, 128, LIMITS),
        false,
    );
    let health = AudioStreamHealth::new("Jack".into());
    let scheduler = CallbackSchedulingHandle::new_jack();
    let mut reported = false;
    let mut output = [1.0_f32; 8];

    fill_callback_with_scheduler(
        &mut output,
        &mut callback_source,
        None,
        &health,
        false,
        &mut reported,
        &scheduler,
    );
    assert_eq!(
        callback_source
            .source_mut()
            .unwrap()
            .profile_snapshot()
            .active_synth_voices,
        1
    );
    assert_eq!(
        guard.trace_for_cpu(1),
        vec![
            SchedulingSyscall::SetAffinity,
            SchedulingSyscall::GetAffinity,
            SchedulingSyscall::SetScheduling,
            SchedulingSyscall::GetScheduling,
        ]
    );
    let setup_trace = guard.trace_for_cpu(1);

    fill_callback_with_scheduler(
        &mut output,
        &mut callback_source,
        None,
        &health,
        false,
        &mut reported,
        &scheduler,
    );
    assert!(
        callback_source
            .source_mut()
            .unwrap()
            .profile_snapshot()
            .active_synth_voices
            >= 1
    );
    assert_eq!(guard.trace_for_cpu(1), setup_trace);
    assert!(health.external_status() == crate::audio_stream_health::AudioStreamStatus::Healthy);
}

#[test]
fn strict_callback_failure_silences_without_source_access_or_retry() {
    let mut outcomes = InjectedSchedulingOutcomes::success();
    outcomes.target_cpu = Some(1);
    outcomes.observed_affinity = Some(CpuMask::single(1) | CpuMask::single(4));
    let guard = install_test_scheduling(outcomes);
    let (engine_tx, engine_rx) = event_queue();
    engine_tx
        .send(rodio_engine_source::EngineEvent::NoteOn {
            instrument_slot: 0,
            note: 60,
            velocity: 100,
            duration_ms: 1_000,
            at: None,
        })
        .unwrap();
    let (mut callback_source, _retirement_waiter) = CallbackSource::new(
        super::EngineSource::with_block_frames(engine_rx, 48_000, 128, LIMITS),
        false,
    );
    let health = AudioStreamHealth::new("Jack".into());
    let scheduler = CallbackSchedulingHandle::new_jack();
    let mut reported = false;
    let mut output = [1.0_f32; 8];

    for _ in 0..2 {
        fill_callback_with_scheduler(
            &mut output,
            &mut callback_source,
            None,
            &health,
            false,
            &mut reported,
            &scheduler,
        );
        assert!(output.iter().all(|sample| sample.to_bits() == 0));
        assert_eq!(
            callback_source
                .source_mut()
                .unwrap()
                .profile_snapshot()
                .active_synth_voices,
            0
        );
    }
    assert_eq!(
        health.external_status(),
        crate::audio_stream_health::AudioStreamStatus::Terminal
    );
    assert_eq!(
        guard.trace_for_cpu(1),
        vec![
            SchedulingSyscall::SetAffinity,
            SchedulingSyscall::GetAffinity,
        ]
    );
    assert!(matches!(
        scheduler.status(),
        crate::audio_priority::CallbackSchedulingStatus::Failed(failure)
            if failure.stage == SchedulingFailureStage::AffinityMismatch
    ));
}

#[test]
fn strict_callback_setup_and_silence_do_not_allocate_or_deallocate() {
    let _guard = install_test_scheduling(InjectedSchedulingOutcomes::success_for_cpu(1));
    let (_engine_tx, engine_rx) = event_queue();
    let (mut callback_source, _retirement_waiter) = CallbackSource::new(
        super::EngineSource::with_block_frames(engine_rx, 48_000, 128, LIMITS),
        false,
    );
    let health = AudioStreamHealth::new("Jack".into());
    let scheduler = CallbackSchedulingHandle::new_jack();
    let mut reported = false;
    let mut output = [1.0_f32; 8];
    let (_, allocations, deallocations) = count_allocations_and_deallocations(|| {
        fill_callback_with_scheduler(
            &mut output,
            &mut callback_source,
            None,
            &health,
            false,
            &mut reported,
            &scheduler,
        );
    });

    assert_eq!((allocations, deallocations), (0, 0));
}

#[test]
fn strict_timeout_records_terminal_failure_without_running_setup() {
    let guard = install_test_scheduling(InjectedSchedulingOutcomes::success_for_cpu(1));
    let scheduler = CallbackSchedulingHandle::new_jack();
    let error = crate::audio_priority::qualify_callback_scheduler(
        "Jack",
        &scheduler,
        std::time::Duration::ZERO,
    )
    .unwrap_err();
    assert!(error.contains("stage=timeout"));
    assert!(guard.trace_for_cpu(1).is_empty());
}

#[test]
fn strict_timeout_wins_during_setup_without_source_advance_or_retry() {
    let (guard, block) = install_blocked_test_scheduling(
        InjectedSchedulingOutcomes::success_for_cpu(1),
        SchedulingSyscall::SetAffinity,
    );
    let (engine_tx, engine_rx) = event_queue();
    engine_tx
        .send(rodio_engine_source::EngineEvent::NoteOn {
            instrument_slot: 0,
            note: 60,
            velocity: 100,
            duration_ms: 1_000,
            at: None,
        })
        .unwrap();
    let (callback_source, _retirement_waiter) = CallbackSource::new(
        super::EngineSource::with_block_frames(engine_rx, 48_000, 128, LIMITS),
        false,
    );
    let health = AudioStreamHealth::new("Jack".into());
    let scheduler = CallbackSchedulingHandle::new_jack();
    let callback_scheduler = scheduler.clone();
    let callback_health = health.clone();
    let callback_thread = std::thread::spawn(move || {
        let mut callback_source = callback_source;
        let mut reported = false;
        let mut output = [1.0_f32; 8];
        fill_callback_with_scheduler(
            &mut output,
            &mut callback_source,
            None,
            &callback_health,
            false,
            &mut reported,
            &callback_scheduler,
        );
        (output, callback_source)
    });

    block.wait_until_entered();
    let expected_error = "Jack audio callback RT placement not qualified: stage=timeout errno=0 requested_cpu=1 requested_policy=SCHED_FIFO requested_priority=70 observed_mask=0x0 observed_policy=0 observed_priority=0";
    assert_eq!(
        crate::audio_priority::qualify_callback_scheduler(
            "Jack",
            &scheduler,
            std::time::Duration::ZERO,
        ),
        Err(expected_error.into())
    );
    assert!(matches!(
        scheduler.status(),
        crate::audio_priority::CallbackSchedulingStatus::TimedOut
    ));

    block.release();
    let (output, mut callback_source) = callback_thread.join().unwrap();
    assert!(output.iter().all(|sample| sample.to_bits() == 0));
    assert_eq!(
        callback_source
            .source_mut()
            .unwrap()
            .profile_snapshot()
            .active_synth_voices,
        0
    );
    let trace = guard.trace_for_cpu(1);
    assert_eq!(
        trace,
        vec![
            SchedulingSyscall::SetAffinity,
            SchedulingSyscall::GetAffinity,
            SchedulingSyscall::SetScheduling,
            SchedulingSyscall::GetScheduling,
        ]
    );

    let mut reported = false;
    let mut second_output = [1.0_f32; 8];
    fill_callback_with_scheduler(
        &mut second_output,
        &mut callback_source,
        None,
        &health,
        false,
        &mut reported,
        &scheduler,
    );
    assert!(second_output.iter().all(|sample| sample.to_bits() == 0));
    assert_eq!(guard.trace_for_cpu(1), trace);
    assert_eq!(health.external_status(), AudioStreamStatus::Terminal);
    assert_eq!(
        crate::audio_priority::qualify_callback_scheduler(
            "Jack",
            &scheduler,
            std::time::Duration::from_millis(250),
        ),
        Err(expected_error.into())
    );
}
