//! The runtime loop both boards run on the octessera-runtime thread. Board
//! differences are limited to audio upkeep and what a power request does.

use crate::encoder_queue::PendingEncoderTurns;
use crate::hardware_runtime_scheduler::{
    is_playing, runner_tick_deadline, DisplaySnapshotDue, HardwareRuntimeScheduler,
};
use crate::host_adapter::PiHostAdapter;
use crate::input::MidiMessage;
use crate::native_scene_pump::NativeScenePump;
use crate::render_loop::RenderWorker;
use crate::runtime_dispatch::{
    handle_deferred_host_work, process_runtime_output, report_runtime_failure, RepeatedFailureLog,
};
#[cfg(feature = "profiling")]
use crate::timing_input::{fail_study, TimingInput};
#[cfg(feature = "profiling")]
use crate::timing_load::TimingLoad;
use crate::ui_profile::UiProfiler;
use octessera_hal::encoder_gpio::HardwareEvent;
use playback_runtime::{HostMessage, NativeRunner, PlaybackRuntime};
use rodio_engine_source::LateTimedEventLog;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const HARDWARE_EVENT_BUDGET: usize = 16;

#[cfg(all(test, board_not_orange))]
mod error_tests;
#[cfg(all(test, board_not_orange))]
mod exit_save_tests;

pub(crate) trait BoardLoop {
    /// Per-iteration audio upkeep; an error ends the loop as an audio fault.
    fn service_audio(
        &mut self,
        playback: &mut PlaybackRuntime,
        runner: &mut NativeRunner,
        adapter: &mut PiHostAdapter,
    ) -> Result<(), String>;

    /// Reacts to a pending power request; `true` ends the loop.
    fn handle_power_request(
        &mut self,
        playback: &PlaybackRuntime,
        runner: &mut NativeRunner,
        adapter: &mut PiHostAdapter,
        render_worker: &RenderWorker,
    ) -> bool;

    fn interrupted(&self) -> bool {
        crate::shutdown_signal::interrupted()
    }
}

pub(crate) struct LoopState {
    pub(crate) scheduler: HardwareRuntimeScheduler,
    pending_encoder_turns: PendingEncoderTurns,
    pub(crate) ui_profiler: UiProfiler,
    pub(crate) native_scenes: NativeScenePump,
    #[cfg(feature = "profiling")]
    pub(crate) timing: Option<TimingInput>,
    late_timed_events: LateTimedEventLog,
    tick_failures: RepeatedFailureLog,
    #[cfg(feature = "profiling")]
    load: Option<TimingLoad>,
}

impl LoopState {
    pub(crate) fn new(scheduler: HardwareRuntimeScheduler) -> Self {
        let ui_profiler = UiProfiler::from_process();
        let mut native_scenes = NativeScenePump::new(Instant::now());
        native_scenes.set_capture_profile_enabled(ui_profiler.enabled());
        Self {
            scheduler,
            pending_encoder_turns: PendingEncoderTurns::default(),
            ui_profiler,
            native_scenes,
            #[cfg(feature = "profiling")]
            timing: None,
            late_timed_events: LateTimedEventLog::new(Instant::now(), ""),
            tick_failures: RepeatedFailureLog::default(),
            #[cfg(feature = "profiling")]
            load: TimingLoad::from_env(Instant::now())
                .unwrap_or_else(|error| fail_study::<PiHostAdapter>(error)),
        }
    }

    #[cfg(feature = "profiling")]
    pub(crate) fn start_study(&mut self, timing: Option<TimingInput>) {
        if let Some(timing) = &timing {
            self.native_scenes
                .study_cutoffs
                .set_targets(timing.plateau_values());
        }
        self.timing = timing;
    }
}

pub(crate) struct LoopInputs<'a> {
    pub(crate) midi_rx: &'a crate::runtime_handoff::Receiver<MidiMessage>,
    pub(crate) input_rx: &'a crate::runtime_handoff::Receiver<HostMessage>,
    pub(crate) encoder_rx: &'a crate::runtime_handoff::Receiver<HardwareEvent>,
}

/// Runs until a power request or a termination signal ends it (`Ok`) or audio
/// upkeep fails (`Err` with the fault). The signal and audio-fault paths write
/// the pending autosave first.
pub(crate) fn run_runtime_loop(
    state: &mut LoopState,
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
    render_worker: &RenderWorker,
    inputs: &LoopInputs<'_>,
    board: &mut impl BoardLoop,
) -> Result<(), String> {
    inputs.midi_rx.also_wake(inputs.input_rx);
    inputs.encoder_rx.also_wake(inputs.input_rx);
    let profile_enabled = state.ui_profiler.enabled();
    let mut last_loop_start = profile_enabled.then(Instant::now);
    loop {
        let loop_start = profile_enabled.then(Instant::now);
        let loop_gap = loop_start
            .zip(last_loop_start)
            .map(|(loop_start, last)| loop_start.duration_since(last));
        last_loop_start = loop_start;
        if board.interrupted() {
            crate::host_power_lifecycle::save_pending_persistence_for_exit(
                playback, runner, adapter,
            );
            if crate::shutdown_signal::stall_exit_requested() {
                eprintln!("Seesaw stall exit save done; exiting for service restart");
                std::process::exit(1);
            }
            return Ok(());
        }
        if advance(state, playback, runner, adapter, render_worker, board) {
            return Ok(());
        }
        let audio = board.service_audio(playback, runner, adapter);
        #[cfg(feature = "profiling")]
        if let (Err(error), Some(_)) = (&audio, &state.timing) {
            fail_study::<PiHostAdapter>(error);
        }
        if let Err(error) = audio {
            crate::host_power_lifecycle::save_pending_persistence_for_exit(
                playback, runner, adapter,
            );
            return Err(error);
        }
        state.late_timed_events.log_increase(Instant::now());
        crate::midi_host::drain_midi_messages(inputs.midi_rx, playback, runner, adapter);
        let host_input_started = profile_enabled.then(Instant::now);
        drain_host_messages(inputs.input_rx, playback, runner, adapter);
        if let Some(started) = host_input_started {
            state.ui_profiler.record_host_input(started.elapsed());
        }
        if advance(state, playback, runner, adapter, render_worker, board) {
            return Ok(());
        }
        drain_encoder_events(
            inputs.encoder_rx,
            &mut state.pending_encoder_turns,
            playback,
            runner,
            adapter,
        );
        #[cfg(feature = "profiling")]
        if let Err(error) = crate::timing_input::tick_if_active(
            &mut state.timing,
            playback,
            runner,
            adapter,
            state.native_scenes.study_cutoffs.acceptances(),
        ) {
            fail_study::<PiHostAdapter>(error);
        }
        #[cfg(feature = "profiling")]
        if let Some(load) = state.load.as_mut() {
            match load.tick(Instant::now(), playback, runner, adapter) {
                Ok(true) => state.load = None,
                Ok(false) => {}
                Err(error) => fail_study::<PiHostAdapter>(error),
            }
        }
        if advance(state, playback, runner, adapter, render_worker, board) {
            return Ok(());
        }
        if let (Some(gap), Some(started)) = (loop_gap, loop_start) {
            state.ui_profiler.record_loop(gap, started.elapsed());
            state.ui_profiler.maybe_report();
        }
        if advance(state, playback, runner, adapter, render_worker, board) {
            return Ok(());
        }
        let now = Instant::now();
        let sleep = state.scheduler.sleep_duration(now, playback, runner);
        #[cfg(feature = "profiling")]
        let sleep = state
            .load
            .as_ref()
            .map_or(sleep, |load| sleep.min(load.until_next_probe(now)));
        wait_for_input(inputs.input_rx, sleep, playback, runner, adapter);
    }
}

/// Sleeps until the next scheduled tick, but wakes as soon as a grid, NeoKey, keyboard, MIDI or
/// encoder input arrives so live input doesn't wait for the tick.
fn wait_for_input(
    input_rx: &crate::runtime_handoff::Receiver<HostMessage>,
    sleep: Duration,
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
) {
    match input_rx.recv_timeout(sleep) {
        Ok(message) if !adapter.shutdown_pending() => {
            dispatch_or_log(playback, runner, adapter, message)
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => std::thread::sleep(sleep),
        _ => {}
    }
}

fn advance(
    state: &mut LoopState,
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
    render_worker: &RenderWorker,
    board: &mut impl BoardLoop,
) -> bool {
    let stop = maybe_advance_runtime(state, playback, runner, adapter, render_worker, board);
    #[cfg(feature = "profiling")]
    if stop && state.timing.is_some() {
        fail_study::<PiHostAdapter>("runtime requested shutdown during the study");
    }
    stop
}

pub(crate) fn drain_host_messages(
    input_rx: &crate::runtime_handoff::Receiver<HostMessage>,
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
) {
    if adapter.shutdown_pending() {
        return;
    }
    for _ in 0..HARDWARE_EVENT_BUDGET {
        let Ok(message) = input_rx.try_recv() else {
            break;
        };
        dispatch_or_log(playback, runner, adapter, message);
    }
}

pub(crate) fn drain_encoder_events(
    event_rx: &crate::runtime_handoff::Receiver<HardwareEvent>,
    pending_encoder_turns: &mut PendingEncoderTurns,
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
) {
    if adapter.shutdown_pending() {
        return;
    }
    let _ =
        crate::encoder_queue::drain_encoder_events(event_rx, pending_encoder_turns, |message| {
            if adapter.shutdown_pending() {
                return Err(());
            }
            dispatch_or_log(playback, runner, adapter, message);
            Ok::<(), ()>(())
        });
}

pub(crate) fn maybe_advance_runtime(
    state: &mut LoopState,
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
    render_worker: &RenderWorker,
    board: &mut impl BoardLoop,
) -> bool {
    let LoopState {
        scheduler,
        ui_profiler,
        native_scenes,
        tick_failures,
        ..
    } = state;
    if adapter.shutdown_pending() {
        return board.handle_power_request(playback, runner, adapter, render_worker);
    }
    let now = Instant::now();
    let runtime_snapshot_requested = if let Some(advance) =
        scheduler.next_runtime_advance(now, playback, runner_tick_deadline(runner))
    {
        let request_snapshot = advance.request_snapshot;
        let revision_before = playback.last_snapshot_revision();
        advance_playback_if_due(
            advance.elapsed,
            advance.lateness,
            request_snapshot,
            playback,
            runner,
            adapter,
            ui_profiler,
        );
        service_runner_tick(playback, runner, adapter, tick_failures);
        let revision_after = playback.last_snapshot_revision();
        let completed_at = Instant::now();
        if request_snapshot {
            scheduler.record_snapshot_attempt(
                completed_at,
                DisplaySnapshotDue::default(),
                revision_before,
                revision_after,
            );
        } else {
            scheduler.observe_snapshot_revision(completed_at, revision_before, revision_after);
        }
        scheduler.record_runtime_advance_complete(
            completed_at,
            playback,
            runner_tick_deadline(runner),
        );
        if adapter.shutdown_pending() {
            return board.handle_power_request(playback, runner, adapter, render_worker);
        }
        request_snapshot
    } else {
        scheduler.observe_snapshot(Instant::now(), playback);
        // The loop woke for an Arp turn due between runtime ticks.
        if runner.next_arp_deadline().is_some_and(|due| due <= now) {
            service_runner_tick(playback, runner, adapter, tick_failures);
        }
        false
    };
    if !runtime_snapshot_requested {
        request_periodic_snapshot_if_due(now, scheduler, playback, runner, adapter);
    }
    native_scenes.poll(runner);
    let mut native_display_due = if is_playing(playback) {
        scheduler.display_snapshot_due(Instant::now(), runner, playback)
    } else {
        DisplaySnapshotDue::default()
    };
    native_display_due.one_shot |= scheduler.snapshot_unpresented(playback);
    let presented_revision = playback.last_snapshot_revision();
    if let Some(captured_at) = native_scenes.submit(
        Instant::now(),
        native_display_due,
        playback,
        runner,
        adapter,
        render_worker,
    ) {
        scheduler.record_native_scene_capture(captured_at, presented_revision);
    }
    if let Some(duration) = native_scenes.take_capture_duration() {
        ui_profiler.record_scene_capture(duration);
    }
    adapter.shutdown_pending()
        && board.handle_power_request(playback, runner, adapter, render_worker)
}

/// Ticks the runner between clock pulses while an XY glide moves, and when an Arp turn is due
/// while the transport does not play. A tick that keeps failing is retried at every wake, so its
/// failures are reported once a second.
fn service_runner_tick(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
    failures: &mut RepeatedFailureLog,
) {
    let arp_due = runner
        .next_arp_deadline()
        .is_some_and(|due| due <= Instant::now());
    if runner.next_xy_glide_deadline().is_none() && !arp_due {
        return;
    }
    let message = HostMessage::TransportPulseStep {
        pulses: 0,
        source: playback.config().sync_source.clone(),
        at_ppqn_pulse: playback
            .last_status()
            .map(|status| status.current_ppqn_pulse),
        request_snapshot: Some(false),
    };
    match playback.dispatch_host_message_music_first(message, runner, adapter) {
        Ok(output) => {
            if let Err(error) = process_runtime_output(playback, runner, adapter, output) {
                failures.report(adapter, "pi runner tick output processing failed", error);
            }
        }
        Err(error) => failures.report(adapter, "pi runner tick failed", error),
    }
    if let Err(error) = handle_deferred_host_work(playback, runner, adapter) {
        failures.report(adapter, "pi runner tick deferred host work failed", error);
    }
}

fn advance_playback_if_due(
    elapsed: Duration,
    lateness: Duration,
    request_snapshot: bool,
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
    ui_profiler: &mut UiProfiler,
) {
    if adapter.shutdown_pending() {
        return;
    }
    let profile_enabled = ui_profiler.enabled();
    if request_snapshot {
        playback.request_next_snapshot();
    }
    let advance_started = profile_enabled.then(Instant::now);
    match playback.advance_duration_music_first_with_output(elapsed, runner, adapter) {
        Ok(output) => {
            if let Err(error) = process_runtime_output(playback, runner, adapter, output) {
                report_runtime_failure(adapter, "pi playback output processing failed", error);
            }
        }
        Err(error) => report_runtime_failure(adapter, "pi playback advance failed", error),
    }
    if let Err(error) = handle_deferred_host_work(playback, runner, adapter) {
        report_runtime_failure(adapter, "pi deferred host work failed", error);
    }
    if let Some(started) = advance_started {
        ui_profiler.record_runtime(lateness, started.elapsed());
    }
}

fn request_periodic_snapshot_if_due(
    now: Instant,
    scheduler: &mut HardwareRuntimeScheduler,
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
) {
    if adapter.shutdown_pending() || is_playing(playback) {
        return;
    }
    let due = scheduler.display_snapshot_due(now, runner, playback);
    if !due.any() {
        return;
    }
    let revision_before = playback.last_snapshot_revision();
    dispatch_or_log(
        playback,
        runner,
        adapter,
        scheduler.display_snapshot_message(playback),
    );
    let revision_after = playback.last_snapshot_revision();
    scheduler.record_snapshot_attempt(now, due, revision_before, revision_after);
}

fn dispatch_or_log(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
    message: HostMessage,
) {
    if let Err(error) = crate::runtime_dispatch::dispatch(playback, runner, adapter, message) {
        report_runtime_failure(adapter, "pi runtime dispatch failed", error);
    }
}
