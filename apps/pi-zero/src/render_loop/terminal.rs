use super::{
    display_off_ack, HardwareRenderCache, HardwareRenderTargets, RenderWorker, SHUTDOWN_ACK_TIMEOUT,
};
use crate::render::render_shutdown_splash;
use crate::render::LatestPresentation;
use crate::render_loop_queue::{reject_pending_command, NativeSceneCommand, RenderCommand};
use crate::seesaw_io::SeesawCommand;
use playback_runtime::{
    oled_frame::{OledPresentationMetrics, OledRuntimeErrorMetadata},
    PresentationScene,
};
#[cfg(test)]
use std::sync::{Arc, Condvar, Mutex};

impl RenderWorker {
    pub(crate) fn publish_shutdown(&self) -> Result<(), String> {
        let (ack_tx, ack_rx) = crate::runtime_handoff::channel();
        let (lock, ready) = &*self.state;
        if let Ok(mut state) = lock.lock() {
            reject_pending_command(&mut state, "render worker was preempted by shutdown");
            state.command = Some(RenderCommand::Shutdown { ack: ack_tx });
            ready.notify_one();
        } else {
            return Err("render worker state mutex poisoned during shutdown".into());
        }
        let ack_result = ack_rx
            .recv_timeout(self.ack_timeout(SHUTDOWN_ACK_TIMEOUT))
            .map_err(|error| format!("render shutdown acknowledgement failed: {error}"))?;
        let worker = self
            .worker
            .lock()
            .ok()
            .and_then(|mut worker| worker.take())
            .ok_or_else(|| "render worker handle unavailable during shutdown".to_string())?;
        worker
            .join()
            .map_err(|_| "render worker panicked during shutdown".to_string())?;
        ack_result
    }

    pub(crate) fn publish_terminal_preserving(
        &self,
        scene: PresentationScene,
        metrics: OledPresentationMetrics,
        error: Option<OledRuntimeErrorMetadata>,
    ) -> Result<(), String> {
        let (completion, _) = crate::runtime_handoff::channel();
        let scene = Box::new(NativeSceneCommand {
            scene,
            metrics,
            error,
            completion,
        });
        let (ack_tx, ack_rx) = crate::runtime_handoff::channel();
        let (lock, ready) = &*self.state;
        if let Ok(mut state) = lock.lock() {
            reject_pending_command(
                &mut state,
                "render worker was preempted by preserving terminal teardown",
            );
            state.command = Some(RenderCommand::PreserveTerminal { scene, ack: ack_tx });
            ready.notify_one();
        } else {
            return Err("render worker state mutex poisoned during terminal teardown".into());
        }
        let ack_result = ack_rx.recv_timeout(self.ack_timeout(SHUTDOWN_ACK_TIMEOUT));
        let worker = self
            .worker
            .lock()
            .ok()
            .and_then(|mut worker| worker.take())
            .ok_or_else(|| "render worker handle unavailable during terminal teardown".to_string());
        // A worker that did not answer may be stuck in a write: joining it could wait forever.
        let ack = ack_result
            .map_err(|error| format!("render terminal teardown acknowledgement failed: {error}"))?;
        worker?
            .join()
            .map_err(|_| "render worker panicked during terminal teardown".to_string())?;
        ack
    }

    /// A worker that answers the last picture with `answer`, or with `None` holds it until the
    /// returned sender lets go.
    #[cfg(test)]
    pub(crate) fn answering_last_picture_for_test(
        answer: Option<Result<(), String>>,
    ) -> (Self, std::sync::mpsc::Sender<()>) {
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let state = Arc::new((Mutex::new(Default::default()), Condvar::new()));
        let worker_state = Arc::clone(&state);
        let bounded_acks = answer.is_none();
        let worker = std::thread::spawn(move || {
            let Ok(Some(RenderCommand::PreserveTerminal { ack, .. })) =
                super::take_next_command(&worker_state, None)
            else {
                panic!("the last picture was not the first command");
            };
            if let Some(answer) = answer {
                let _ = ack.send(answer);
            } else {
                let _ = release_rx.recv_timeout(crate::test_hang_guard::TEST_HANG_GUARD);
            }
        });
        let worker = Self {
            state,
            worker: Arc::new(Mutex::new(Some(worker))),
            bounded_acks,
        };
        (worker, release_tx)
    }

    #[cfg_attr(board_not_orange, allow(dead_code))]
    pub(crate) fn is_terminated(&self) -> bool {
        self.worker.lock().map_or(true, |worker| worker.is_none())
    }

    #[cfg(test)]
    #[cfg_attr(board_not_orange, allow(dead_code))]
    pub(crate) fn terminated_for_test() -> Self {
        Self {
            state: Arc::new((Mutex::new(Default::default()), Condvar::new())),
            worker: Arc::new(Mutex::new(None)),
            bounded_acks: true,
        }
    }

    pub(crate) fn abort(&self) -> Result<(), String> {
        let (ack_tx, ack_rx) = crate::runtime_handoff::channel();
        let (lock, ready) = &*self.state;
        if let Ok(mut state) = lock.lock() {
            reject_pending_command(&mut state, "render worker was preempted by abort");
            state.command = Some(RenderCommand::Abort { ack: ack_tx });
            ready.notify_one();
        } else {
            return Err("render worker state mutex poisoned during abort".into());
        }
        let result = ack_rx
            .recv_timeout(self.ack_timeout(SHUTDOWN_ACK_TIMEOUT))
            .map_err(|error| format!("render abort acknowledgement failed: {error}"))?;
        let worker = self
            .worker
            .lock()
            .ok()
            .and_then(|mut worker| worker.take())
            .ok_or_else(|| "render worker handle unavailable during abort".to_string())?;
        worker
            .join()
            .map_err(|_| "render worker panicked during abort".to_string())?;
        result
    }
}

pub(super) fn handle_shutdown(targets: &mut HardwareRenderTargets) -> Result<(), String> {
    render_shutdown_splash(&mut targets.oled);
    let _ = targets
        .seesaw_tx
        .send(SeesawCommand::GridFrame([[0; 3]; 64]));
    let _ = targets
        .seesaw_tx
        .send(SeesawCommand::NeoKeyColors([[0; 3]; 4]));
    display_off_ack(targets.oled.display_off())
}

pub(super) fn handle_preserve_terminal(
    targets: &mut HardwareRenderTargets,
    cache: &mut HardwareRenderCache,
    terminal: &LatestPresentation,
) -> Result<(), String> {
    let mut errors = Vec::new();
    if let Err(error) = terminal.force_oled(targets, cache) {
        errors.push(format!("terminal OLED frame write failed: {error}"));
    }
    if let Err(error) = targets
        .seesaw_tx
        .send(SeesawCommand::GridFrame([[0; 3]; 64]))
    {
        errors.push(format!("grid LED zeroing failed: {error}"));
    }
    if let Err(error) = targets
        .seesaw_tx
        .send(SeesawCommand::NeoKeyColors([[0; 3]; 4]))
    {
        errors.push(format!("NeoKey LED zeroing failed: {error}"));
    }
    if let Err(error) = targets.oled.detach_preserving() {
        errors.push(format!("OLED preserving detach failed: {error}"));
    }
    if let Some(handoff) = targets.oled_handoff.as_mut() {
        if let Err(error) = handoff.detach_preserving() {
            errors.push(format!("OLED handoff preserving detach failed: {error}"));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}
