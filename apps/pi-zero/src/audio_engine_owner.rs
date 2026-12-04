use rodio_engine_source::{EngineEvent, EngineEventSender, QueueKind, QueueSendError};
use std::sync::{Arc, Mutex, MutexGuard};

/// The DAC stream's engine event queue, while the stream is open.
#[derive(Clone)]
pub(crate) struct AudioEngineOwner {
    state: Arc<Mutex<EngineOwnerState>>,
}

type EngineOwnerState = Option<EngineEventSender>;

#[derive(Debug)]
pub(crate) enum AudioSendError {
    Queue(QueueSendError),
    Lock,
}

impl std::fmt::Display for AudioSendError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Queue(error) => error.fmt(formatter),
            Self::Lock => formatter.write_str("audio engine owner lock failed"),
        }
    }
}

impl AudioEngineOwner {
    pub(crate) fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(None)),
        }
    }

    fn lock(&self) -> Result<MutexGuard<'_, EngineOwnerState>, AudioSendError> {
        self.state.lock().map_err(|_| AudioSendError::Lock)
    }

    pub(crate) fn send(&self, event: EngineEvent) -> Result<(), AudioSendError> {
        let mut state = self.lock()?;
        let Some(tx) = state.as_ref() else {
            return Ok(());
        };
        let (result, disconnected) =
            send_result(tx.send(event), || tx.send(EngineEvent::AllNotesOff));
        if disconnected {
            *state = None;
        }
        result
    }

    pub(crate) fn attach(&self, tx: EngineEventSender) -> Result<(), String> {
        *self.lock().map_err(|error| error.to_string())? = Some(tx);
        Ok(())
    }

    pub(crate) fn detach(&self) {
        if let Ok(mut state) = self.state.lock() {
            *state = None;
        }
    }

    #[cfg(test)]
    pub(crate) fn attached(tx: EngineEventSender) -> Self {
        Self {
            state: Arc::new(Mutex::new(Some(tx))),
        }
    }

    #[cfg(test)]
    pub(crate) fn is_attached(&self) -> bool {
        self.state
            .lock()
            .map(|state| state.is_some())
            .unwrap_or(false)
    }
}

/// Maps a send result to the caller's error and whether the engine is gone.
/// A full musical queue gets emergency silence; a full latest-value queue is
/// only reported, since the next update supersedes it.
fn send_result(
    result: Result<(), QueueSendError>,
    send_emergency: impl FnOnce() -> Result<(), QueueSendError>,
) -> (Result<(), AudioSendError>, bool) {
    match result {
        Ok(()) => (Ok(()), false),
        Err(
            error @ QueueSendError::Full {
                queue: QueueKind::Latest,
            },
        ) => (Err(AudioSendError::Queue(error)), false),
        Err(error @ QueueSendError::Full { .. }) => {
            let disconnected = matches!(send_emergency(), Err(QueueSendError::Disconnected { .. }));
            (Err(AudioSendError::Queue(error)), disconnected)
        }
        Err(error @ QueueSendError::Disconnected { .. }) => {
            (Err(AudioSendError::Queue(error)), true)
        }
    }
}

#[cfg(test)]
mod tests;
