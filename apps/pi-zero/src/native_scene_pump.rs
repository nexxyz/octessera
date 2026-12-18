use crate::hardware_runtime_scheduler::DisplaySnapshotDue;
use crate::host_adapter::PiHostAdapter;
use crate::render_loop::RenderWorker;
use playback_runtime::{NativeRunner, PlaybackRuntime, RuntimeUserDataTransferPhase};
use std::sync::mpsc::TryRecvError;
use std::time::Instant;

struct PendingNativeScene {
    generation: u64,
    /// The transfer question the scene shows, none when a full-screen runtime error covers it.
    transfer_question: Option<RuntimeUserDataTransferPhase>,
    #[cfg(feature = "profiling")]
    cutoff_value: Option<u16>,
    receiver: crate::runtime_handoff::Receiver<crate::render_loop_queue::NativeSceneCompletion>,
}

pub(crate) struct NativeScenePump {
    pending: Vec<PendingNativeScene>,
    generation: Option<u64>,
    last_submission: Instant,
    profile_capture: bool,
    capture_duration: Option<std::time::Duration>,
    #[cfg(feature = "profiling")]
    pub(crate) study_cutoffs: crate::timing_input::CutoffFrames,
    #[cfg(test)]
    capture_count: usize,
}

impl NativeScenePump {
    pub(crate) fn new(now: Instant) -> Self {
        Self {
            pending: Vec::new(),
            generation: None,
            last_submission: now
                .checked_sub(crate::hardware_runtime_scheduler::SNAPSHOT_TICK)
                .unwrap_or(now),
            profile_capture: false,
            capture_duration: None,
            #[cfg(feature = "profiling")]
            study_cutoffs: Default::default(),
            #[cfg(test)]
            capture_count: 0,
        }
    }

    pub(crate) fn poll(&mut self, runner: &mut NativeRunner) {
        let mut completed = Vec::new();
        self.pending
            .retain(|pending| match pending.receiver.try_recv() {
                Ok(receipt) => {
                    #[cfg(feature = "profiling")]
                    self.study_cutoffs
                        .record_frame(pending.cutoff_value, &receipt);
                    completed.push((
                        pending.generation,
                        pending.transfer_question.clone(),
                        receipt,
                    ));
                    false
                }
                Err(TryRecvError::Empty) => true,
                Err(TryRecvError::Disconnected) => {
                    if self.generation == Some(pending.generation) {
                        self.generation = None;
                    }
                    false
                }
            });
        for (pending_generation, transfer_question, receipt) in completed {
            if receipt.result.is_ok() {
                runner.acknowledge_display_scene(receipt.generation, transfer_question);
                debug_assert!(receipt.frame_revision.is_some());
            }
            if self.generation == Some(receipt.generation)
                || (receipt.result.is_err() && self.generation == Some(pending_generation))
            {
                self.generation = None;
            }
        }
    }

    pub(crate) fn submit(
        &mut self,
        now: Instant,
        due: DisplaySnapshotDue,
        playback: &PlaybackRuntime,
        runner: &mut NativeRunner,
        host: &mut PiHostAdapter,
        worker: &RenderWorker,
    ) -> Option<Instant> {
        self.capture_duration = None;
        let pending_generation = runner.pending_display_scene_generation();
        if self.generation.is_some_and(|generation| {
            pending_generation.is_none() || pending_generation == Some(generation)
        }) {
            return None;
        }
        if pending_generation.is_none() && !due.any() {
            return None;
        }
        if now.duration_since(self.last_submission)
            < crate::hardware_runtime_scheduler::SNAPSHOT_TICK
        {
            return None;
        }
        #[cfg(test)]
        {
            self.capture_count += 1;
        }
        let capture_started = self.profile_capture.then(Instant::now);
        let capture = runner.capture_display_scene();
        if let Some(started) = capture_started {
            self.capture_duration = Some(started.elapsed());
        }
        let Ok(scene) = capture else {
            return None;
        };
        let generation = scene.generation();
        if self.generation == Some(generation) {
            return None;
        }
        let (metrics, error) = playback.native_presentation_state();
        let transfer_question = scene
            .transfer_question()
            .filter(|_| !playback.shows_full_screen_error())
            .cloned();
        #[cfg(feature = "profiling")]
        let cutoff_value = self
            .study_cutoffs
            .displayed_cutoff(&scene, &metrics, &error);
        let captured_at = Instant::now();
        self.last_submission = captured_at;
        host.core.observe_keyboard_capture_mode(scene.hdmi_mode());
        if let Ok(receiver) = worker.publish_native_scene(scene, metrics, error) {
            self.pending.push(PendingNativeScene {
                generation,
                transfer_question,
                #[cfg(feature = "profiling")]
                cutoff_value,
                receiver,
            });
            self.generation = Some(generation);
        }
        Some(captured_at)
    }

    pub(crate) fn set_capture_profile_enabled(&mut self, enabled: bool) {
        self.profile_capture = enabled;
    }

    pub(crate) fn take_capture_duration(&mut self) -> Option<std::time::Duration> {
        self.capture_duration.take()
    }
}

#[cfg(all(test, board_orange))]
mod orange_tests;
#[cfg(all(test, board_not_orange))]
mod raspberry_tests;
#[cfg(all(test, board_not_orange))]
mod transfer_question_tests;
