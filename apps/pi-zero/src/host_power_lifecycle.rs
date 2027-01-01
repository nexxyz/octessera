//! The ordinary reboot/shutdown lifecycle on the shared host: save, silence,
//! show the terminal frame, then hand the board its power command, which a failed
//! silence and a late or failed frame do not stop. It writes the pending autosave
//! first, as a termination signal does before the app exits.

use crate::host_adapter::PiHostAdapter;
use crate::power_lifecycle::{
    run_power_lifecycle, PowerAction, PowerLifecycleCallbacks, PowerLifecycleFailure,
};
use crate::render_loop::RenderWorker;
use crate::render_loop_queue::NativeSceneCompletion;
use crate::runtime_dispatch::{dispatch_runtime_message, process_runtime_output};
use crate::runtime_handoff::Receiver;
use playback_runtime::{
    recording_left_unfinished, HostAdapter, NativeRunner, PlaybackRuntime, RuntimeOperation,
};
use std::time::{Duration, Instant};

pub(crate) fn run_ordinary_power_lifecycle(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
    render_worker: &RenderWorker,
    action: PowerAction,
    submit_power: impl FnMut(PowerAction) -> Result<(), String>,
) -> Result<(), PowerLifecycleFailure> {
    let mut callbacks = HostPowerCallbacks {
        playback,
        runner,
        adapter,
        render_worker,
        submit_power,
    };
    run_power_lifecycle(action, &mut callbacks)
}

/// `false` keeps the runtime running: the recovery save failed, before anything was silenced.
pub(crate) fn power_lifecycle_ends_run(result: &Result<(), PowerLifecycleFailure>) -> bool {
    let Err(failure) = result else {
        return true;
    };
    eprintln!("pi power lifecycle failed: {failure}");
    failure.ends_run()
}

#[cfg(not(test))]
pub(crate) const EXIT_SAVE_BARRIER_TIMEOUT: Duration = Duration::from_secs(5);
#[cfg(test)]
pub(crate) const EXIT_SAVE_BARRIER_TIMEOUT: Duration = crate::test_hang_guard::TEST_HANG_GUARD;

/// Writes now what the coalesced autosave would have written later. Notes stop and a running
/// recording ends first, so nothing hangs while the store catches up.
pub(crate) fn save_pending_persistence_for_exit(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
) {
    save_pending_persistence_for_exit_within(playback, runner, adapter, EXIT_SAVE_BARRIER_TIMEOUT);
}

pub(crate) fn save_pending_persistence_for_exit_within(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
    barrier_timeout: Duration,
) {
    if let Err(error) = stop_notes_and_recording(adapter) {
        eprintln!("pi exit recording stop failed: {error}");
    }
    write_pending_saves(playback, runner, adapter, barrier_timeout);
}

/// An `Err` is a recording that did not finish its file; its partial file is kept.
fn stop_notes_and_recording(adapter: &mut PiHostAdapter) -> Result<(), String> {
    if let Err(error) = HostAdapter::silence_internal_audio(adapter) {
        eprintln!("pi exit silence failed: {error}");
    }
    if let Err(error) = HostAdapter::panic_external_midi(adapter) {
        eprintln!("pi exit MIDI panic failed: {error}");
    }
    adapter.stop_recording()
}

/// Queued jobs finish first, so a default write already in flight frees its slot; a store worker
/// that does not catch up in time still gets the save queued behind it.
fn write_pending_saves(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
    barrier_timeout: Duration,
) {
    runner.abandon_restart_edit_for_exit();
    runner.make_deferred_work_due_now();
    if let Err(error) = adapter.wait_for_queued_store_jobs(barrier_timeout) {
        eprintln!("pi exit save is queued behind unfinished store jobs: {error}");
    }
    read_back_finished_store_jobs(playback, runner, adapter);
    if let Err(error) = settle_deferred_work_for_exit(playback, runner, adapter) {
        eprintln!("pi exit could not finish the waiting Factory load and autosave: {error}");
        runner.make_deferred_work_due_now();
    }
    let result = adapter
        .flush_native_persistence_at(playback, runner, Instant::now(), true)
        .into_iter()
        .try_for_each(|message| dispatch_runtime_message(playback, runner, adapter, message))
        .and_then(|()| adapter.wait_for_queued_store_jobs(barrier_timeout));
    if let Err(error) = result {
        eprintln!("pi exit save failed: {error}");
    }
}

/// A save the store worker already finished still counts as pending in the runner until its
/// result is read back, and a pending System save holds the patch's Auto Save off. A result that
/// fails to dispatch is logged and the exit save goes on.
fn read_back_finished_store_jobs(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
) {
    for message in adapter.drain_platform_results_for_runner(runner, EXIT_RESULT_BUDGET) {
        if let Err(error) = dispatch_runtime_message(playback, runner, adapter, message) {
            eprintln!("pi exit could not read back a finished store job: {error}");
        }
    }
}

const EXIT_RESULT_BUDGET: usize = 64;

/// Builds a Factory load still waiting, then pulls in the autosave debounce the build may have
/// started. It polls the runner directly because the host's own deferred pass stands down once a
/// power request is pending.
fn settle_deferred_work_for_exit(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
) -> Result<(), String> {
    runner.make_deferred_work_due_now();
    let responses = runner.poll_deferred_menu_apply_music_first()?;
    if !responses.is_empty() {
        let output = playback.dispatch_runner_messages(responses, runner, adapter)?;
        process_runtime_output(playback, runner, adapter, output)?;
    }
    runner.make_deferred_work_due_now();
    Ok(())
}

/// Shows the current scene as the terminal frame before power goes away.
pub(crate) fn publish_terminal_frame(
    playback: &PlaybackRuntime,
    runner: &mut NativeRunner,
    render_worker: &RenderWorker,
) -> Result<(), String> {
    let scene = runner.capture_display_scene()?;
    let (metrics, error) = playback.native_presentation_state();
    render_worker.publish_terminal_preserving(scene, metrics, error)
}

/// Shows the current scene while the lifecycle still has work to do; a picture that cannot be
/// shown holds nothing up.
fn publish_passing_frame(
    playback: &PlaybackRuntime,
    runner: &mut NativeRunner,
    render_worker: &RenderWorker,
) -> Option<Receiver<NativeSceneCompletion>> {
    let (metrics, error) = playback.native_presentation_state();
    runner
        .capture_display_scene()
        .and_then(|scene| render_worker.publish_native_scene(scene, metrics, error))
        .inspect_err(|error| eprintln!("pi power picture was not shown: {error}"))
        .ok()
}

#[cfg(not(test))]
fn hold_unfinished_recording_popup(_popup: Option<Receiver<NativeSceneCompletion>>) {
    std::thread::sleep(playback_runtime::RECORDING_LEFT_POPUP);
}

/// Waits for the popup's picture instead of its time on screen.
#[cfg(test)]
fn hold_unfinished_recording_popup(popup: Option<Receiver<NativeSceneCompletion>>) {
    if let Some(popup) = popup {
        let _ = popup.recv_timeout(crate::test_hang_guard::TEST_HANG_GUARD);
    }
}

struct HostPowerCallbacks<'a, F> {
    playback: &'a mut PlaybackRuntime,
    runner: &'a mut NativeRunner,
    adapter: &'a mut PiHostAdapter,
    render_worker: &'a RenderWorker,
    submit_power: F,
}

impl<F: FnMut(PowerAction) -> Result<(), String>> PowerLifecycleCallbacks
    for HostPowerCallbacks<'_, F>
{
    fn save_recovery(&mut self) -> Result<(), String> {
        self.adapter.core.take_recovery_save_status()?;
        publish_passing_frame(self.playback, self.runner, self.render_worker);
        let recording = stop_notes_and_recording(self.adapter);
        write_pending_saves(
            self.playback,
            self.runner,
            self.adapter,
            EXIT_SAVE_BARRIER_TIMEOUT,
        );
        if let Err(error) = recording {
            self.playback.latch_facts(recording_left_unfinished(&error));
            let popup = publish_passing_frame(self.playback, self.runner, self.render_worker);
            hold_unfinished_recording_popup(popup);
            self.playback.clear_error(RuntimeOperation::Recording);
        }
        Ok(())
    }

    fn panic_external_midi(&mut self) -> Result<(), String> {
        HostAdapter::panic_external_midi(self.adapter).map_err(|error| error.to_string())
    }

    fn silence_internal_audio(&mut self) -> Result<(), String> {
        HostAdapter::silence_internal_audio(self.adapter).map_err(|error| error.to_string())
    }

    fn acknowledge_terminal(&mut self, _action: PowerAction) -> Result<(), String> {
        publish_terminal_frame(self.playback, self.runner, self.render_worker)
    }

    fn submit_power(&mut self, action: PowerAction) -> Result<(), String> {
        (self.submit_power)(action)
    }
}

#[cfg(test)]
mod tests {
    use super::power_lifecycle_ends_run;
    use crate::power_lifecycle::{PowerAction, PowerLifecycleFailure, PowerLifecyclePhase};

    fn failed(phase: PowerLifecyclePhase) -> Result<(), PowerLifecycleFailure> {
        Err(PowerLifecycleFailure {
            action: PowerAction::Shutdown,
            phase,
            message: "test".into(),
        })
    }

    #[test]
    fn only_a_failed_recovery_save_keeps_the_runtime_running() {
        assert!(!power_lifecycle_ends_run(&failed(
            PowerLifecyclePhase::RecoverySave
        )));
        assert!(power_lifecycle_ends_run(&failed(
            PowerLifecyclePhase::PowerSubmit
        )));
        assert!(power_lifecycle_ends_run(&Ok(())));
    }
}
