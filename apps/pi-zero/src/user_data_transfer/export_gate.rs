use super::*;
use crate::audio_priority::{LiftedMemoryLock, ProcessMemory};

pub(super) const EXPORT_CONFIRM_LIFETIME: Duration = Duration::from_secs(60);
const TRANSPORT_STOP_WAIT: Duration = if cfg!(test) {
    Duration::from_millis(400)
} else {
    Duration::from_secs(3)
};
const FRESH_TRANSPORT_WAIT: Duration = Duration::from_millis(250);

/// Where an HTTP export stands. An export runs with playback stopped: while the transport plays
/// it waits on the device for Main (stop and export) or Back (cancel).
pub(super) enum ExportGate {
    Idle,
    Asking {
        deadline: Instant,
        answer: Option<bool>,
    },
    Running,
}

pub(super) struct ExportError {
    pub(super) status: u16,
    pub(super) code: &'static str,
    pub(super) detail: &'static str,
}

/// The runtime refuses every transport start while this is held; dropping it lets playback start.
pub(super) struct PlaybackHold(Arc<AtomicBool>);

impl PlaybackHold {
    pub(super) fn new(flag: &Arc<AtomicBool>) -> Self {
        flag.store(true, Ordering::Release);
        Self(flag.clone())
    }
}

impl Drop for PlaybackHold {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Held for as long as an export runs, with playback held.
pub(super) struct ExportRun {
    inner: Arc<TransferInner>,
    _hold: PlaybackHold,
}

impl Drop for ExportRun {
    fn drop(&mut self) {
        if let Ok(mut state) = self.inner.state.lock() {
            state.export = ExportGate::Idle;
        }
    }
}

fn error(status: u16, code: &'static str, detail: &'static str) -> ExportError {
    ExportError {
        status,
        code,
        detail,
    }
}

fn end_question(inner: &TransferInner) {
    if let Ok(mut state) = inner.state.lock() {
        state.export = ExportGate::Idle;
        queue_transfer_status(&mut state);
    }
}

/// Returns once the export may run: at once when the transport is stopped, otherwise after the
/// device answered the question and the runtime stopped playback.
pub(super) fn begin_export(
    inner: &Arc<TransferInner>,
    client_gone: &dyn Fn() -> bool,
) -> Result<ExportRun, ExportError> {
    {
        let mut state = inner
            .state
            .lock()
            .map_err(|_| error(503, "unavailable", "the transfer is unavailable"))?;
        if !matches!(state.export, ExportGate::Idle) {
            return Err(error(409, "export_busy", "another export is running"));
        }
        match state.restore {
            RestoreState::None | RestoreState::Finished { .. } => {}
            RestoreState::Pending(_) => {
                return Err(error(
                    409,
                    "export_busy",
                    "a restore is waiting for Main or Back on the device: answer it first",
                ));
            }
            RestoreState::Restoring { .. } => {
                return Err(error(409, "export_busy", "a restore is running"));
            }
        }
        state.export = ExportGate::Running;
    }
    let run = ExportRun {
        inner: inner.clone(),
        _hold: PlaybackHold::new(&inner.playback_hold),
    };
    wait_for_fresh_transport_state(inner);
    if !inner.playing.load(Ordering::Acquire) {
        inner.stop_requested.store(true, Ordering::Release);
        return verified_stop(inner, run);
    }
    {
        let mut state = inner
            .state
            .lock()
            .map_err(|_| error(503, "unavailable", "the transfer is unavailable"))?;
        state.export = ExportGate::Asking {
            deadline: Instant::now() + inner.export_confirm_lifetime(),
            answer: None,
        };
        queue_transfer_status(&mut state);
    }
    loop {
        thread::sleep(ACCEPT_POLL);
        let verdict = {
            let state = inner
                .state
                .lock()
                .map_err(|_| error(503, "unavailable", "the transfer is unavailable"))?;
            match &state.export {
                _ if inner.stop.load(Ordering::Acquire) => {
                    Some(error(410, "transfer_closed", "the transfer was closed"))
                }
                ExportGate::Asking {
                    answer: Some(true), ..
                } => break,
                ExportGate::Asking {
                    answer: Some(false),
                    ..
                } => Some(error(
                    409,
                    "export_declined",
                    "Stop playback to export: it was canceled on the device",
                )),
                ExportGate::Asking { answer: None, .. } if client_gone() => Some(error(
                    409,
                    "export_abandoned",
                    "the download was closed before the device answered",
                )),
                ExportGate::Asking { deadline, .. } if Instant::now() >= *deadline => Some(error(
                    409,
                    "export_not_confirmed",
                    "Stop playback to export: nobody confirmed on the device",
                )),
                _ => None,
            }
        };
        if let Some(refusal) = verdict {
            end_question(inner);
            return Err(refusal);
        }
    }
    verified_stop(inner, run)
}

/// The export runs only once the runtime has acknowledged a stop, so a Play the published state
/// has not shown cannot run through it.
fn verified_stop(inner: &Arc<TransferInner>, run: ExportRun) -> Result<ExportRun, ExportError> {
    if !wait_for_transport_stop(inner) {
        end_question(inner);
        return Err(error(
            503,
            "playback_not_stopped",
            "Stop playback to export: the device did not stop in time",
        ));
    }
    if let Ok(mut state) = inner.state.lock() {
        state.export = ExportGate::Running;
    }
    Ok(run)
}

/// A start the runner took just before the hold was set may not be published yet. The runtime
/// publishes after every output, and the output of that start follows it at once, so the next
/// publication after the hold is fresh. A loop with nothing to publish has no start pending, so
/// the wait ends after at most 250 ms and the verified stop that follows covers the rest.
fn wait_for_fresh_transport_state(inner: &TransferInner) {
    let seen = inner.transport_publications.load(Ordering::Acquire);
    let deadline = Instant::now() + FRESH_TRANSPORT_WAIT;
    while inner.transport_publications.load(Ordering::Acquire) == seen && Instant::now() < deadline
    {
        thread::sleep(Duration::from_millis(5));
    }
}

/// Whether the client hung up: a non-blocking peek reads end-of-stream or an error.
pub(super) fn peer_closed(stream: &std::net::TcpStream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return false;
    }
    let mut byte = [0_u8; 1];
    let closed = match stream.peek(&mut byte) {
        Ok(read) => read == 0,
        Err(error) => error.kind() != std::io::ErrorKind::WouldBlock,
    };
    let _ = stream.set_nonblocking(false);
    closed
}

/// Runs `work` with playback held and the memory lock lifted. The lock comes back, after the
/// heap is trimmed, before the hold ends, so playback can never start unlocked.
pub(super) fn run_export<M: ProcessMemory, T>(
    inner: &Arc<TransferInner>,
    memory: M,
    client_gone: &dyn Fn() -> bool,
    work: impl FnOnce() -> T,
) -> Result<T, ExportError> {
    let _run = begin_export(inner, client_gone)?;
    let _memory = LiftedMemoryLock::lift(memory);
    Ok(work())
}

/// Waits until the runtime has stopped the transport an approval asked it to stop.
pub(super) fn wait_for_transport_stop(inner: &TransferInner) -> bool {
    let deadline = Instant::now() + TRANSPORT_STOP_WAIT;
    loop {
        if !inner.stop_requested.load(Ordering::Acquire) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(ACCEPT_POLL);
    }
}

impl UserDataTransferService {
    /// The flag the runner watches: while it is set no way of starting the transport works.
    pub(crate) fn playback_hold_flag(&self) -> Arc<AtomicBool> {
        self.inner.playback_hold.clone()
    }

    /// The runtime reports whether the transport plays, so an export knows whether to ask.
    pub(crate) fn observe_transport_playing(&self, playing: bool) {
        self.inner.playing.store(playing, Ordering::Release);
        self.inner
            .transport_publications
            .fetch_add(1, Ordering::Release);
    }

    /// An approval on the device asked for playback to stop; the runtime then calls
    /// `transport_stopped`.
    pub(crate) fn transport_stop_requested(&self) -> bool {
        self.inner.stop_requested.load(Ordering::Acquire)
    }

    /// Answers every stop request like the Pi loop does, for tests with no loop; ends with the
    /// service.
    #[cfg(test)]
    pub(super) fn test_acknowledge_stops(&self) {
        let inner = Arc::downgrade(&self.inner);
        thread::spawn(move || {
            while let Some(inner) = inner.upgrade() {
                inner.stop_requested.store(false, Ordering::Release);
                drop(inner);
                thread::sleep(Duration::from_millis(2));
            }
        });
    }

    #[cfg(test)]
    pub(crate) fn test_request_transport_stop(&self) {
        self.inner.stop_requested.store(true, Ordering::Release);
    }

    pub(crate) fn transport_stopped(&self) {
        self.inner.stop_requested.store(false, Ordering::Release);
    }

    /// Main or Back on the export question. `false` when no question is open.
    pub(super) fn answer_export(&self, approved: bool) -> bool {
        let Ok(mut state) = self.inner.state.lock() else {
            return false;
        };
        let ExportGate::Asking { answer, .. } = &mut state.export else {
            return false;
        };
        if answer.is_some() {
            return false;
        }
        *answer = Some(approved);
        if approved {
            self.inner.stop_requested.store(true, Ordering::Release);
        }
        queue_transfer_status(&mut state);
        true
    }
}
