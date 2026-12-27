//! The ordinary reboot/shutdown lifecycle on the shared host: save, silence,
//! show the terminal frame, then hand the board its power command. It writes the
//! pending autosave first, as a termination signal does before the app exits.

use crate::host_adapter::PiHostAdapter;
use crate::power_lifecycle::{
    PowerAction, PowerLifecycle, PowerLifecycleCallbacks, PowerLifecycleResult,
};
use crate::render_loop::RenderWorker;
use crate::runtime_dispatch::{dispatch_runtime_message, process_runtime_output};
use playback_runtime::{HostAdapter, NativeRunner, PlaybackRuntime};
use std::time::{Duration, Instant};

pub(crate) fn run_ordinary_power_lifecycle(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
    render_worker: &RenderWorker,
    action: PowerAction,
    submit_power: impl FnMut(PowerAction) -> Result<(), String>,
) -> PowerLifecycleResult {
    let mut callbacks = HostPowerCallbacks {
        playback,
        runner,
        adapter,
        render_worker,
        submit_power,
    };
    PowerLifecycle::default().execute(action, &mut callbacks)
}

/// `false` keeps the runtime running: a lifecycle that failed before it was accepted (the
/// recovery save failed) has silenced nothing.
pub(crate) fn power_lifecycle_ends_run(result: &PowerLifecycleResult) -> bool {
    match result {
        PowerLifecycleResult::Submitted => true,
        PowerLifecycleResult::Failed(failure) => {
            eprintln!("pi power lifecycle failed: {failure}");
            failure.accepted
        }
        PowerLifecycleResult::Duplicate => {
            eprintln!("pi power lifecycle rejected a duplicate request");
            true
        }
    }
}

pub(crate) const EXIT_SAVE_BARRIER_TIMEOUT: Duration = Duration::from_secs(5);

/// Writes now what the coalesced autosave would have written later. Notes stop and a running
/// recording ends first, so nothing hangs while the store catches up. Queued jobs finish first,
/// so a default write already in flight frees its slot; a store worker that does not catch up in
/// time still gets the save queued behind it.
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
    if let Err(error) = HostAdapter::silence_internal_audio(adapter) {
        eprintln!("pi exit silence failed: {error}");
    }
    if let Err(error) = HostAdapter::panic_external_midi(adapter) {
        eprintln!("pi exit MIDI panic failed: {error}");
    }
    if let Err(error) = adapter.stop_recording() {
        eprintln!("pi exit recording stop failed: {error}");
    }
    runner.abandon_restart_edit_for_exit();
    runner.make_deferred_work_due_now();
    if let Err(error) = adapter.wait_for_queued_store_jobs(barrier_timeout) {
        eprintln!("pi exit save is queued behind unfinished store jobs: {error}");
    }
    read_back_finished_store_jobs(playback, runner, adapter);
    if let Err(error) = settle_deferred_work_for_exit(playback, runner, adapter) {
        eprintln!("pi exit could not settle deferred menu work: {error}");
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

/// One deferred apply can schedule an autosave or leave another apply waiting behind it, so
/// poll until no menu work is left, then pull the autosave debounce in. It polls the runner
/// directly because the host's own deferred pass stands down once a power request is pending.
fn settle_deferred_work_for_exit(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
) -> Result<(), String> {
    for _ in 0..EXIT_DEFERRED_PASSES {
        runner.make_deferred_work_due_now();
        let responses = runner.poll_deferred_menu_apply_music_first()?;
        if !responses.is_empty() {
            let output = playback.dispatch_runner_messages(responses, runner, adapter)?;
            process_runtime_output(playback, runner, adapter, output)?;
        }
        if !runner.menu_work_pending() {
            break;
        }
    }
    if runner.menu_work_pending() {
        eprintln!(
            "pi exit left deferred menu work unapplied: {}",
            runner.pending_menu_work_label()
        );
    }
    runner.make_deferred_work_due_now();
    Ok(())
}

const EXIT_DEFERRED_PASSES: usize = 8;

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
        self.adapter.save_recovery_for_power()?;
        save_pending_persistence_for_exit(self.playback, self.runner, self.adapter);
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
    use crate::power_lifecycle::{
        PowerAction, PowerLifecycleFailure, PowerLifecyclePhase, PowerLifecycleResult,
    };

    fn failed(accepted: bool) -> PowerLifecycleResult {
        PowerLifecycleResult::Failed(PowerLifecycleFailure {
            action: PowerAction::Shutdown,
            phase: if accepted {
                PowerLifecyclePhase::PowerSubmit
            } else {
                PowerLifecyclePhase::RecoverySave
            },
            message: "test".into(),
            accepted,
        })
    }

    #[test]
    fn only_an_unaccepted_failure_keeps_the_runtime_running() {
        assert!(!power_lifecycle_ends_run(&failed(false)));
        assert!(power_lifecycle_ends_run(&failed(true)));
        assert!(power_lifecycle_ends_run(&PowerLifecycleResult::Submitted));
        assert!(power_lifecycle_ends_run(&PowerLifecycleResult::Duplicate));
    }
}
