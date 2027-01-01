use super::*;
use expiry::end_session_state;
use expiry::outlives_deadline;
pub(super) use expiry::{deadline_passed, revoke_inner};
use status::{identified_transfer_status, transfer_closed_status, transfer_status_for_state};
pub(super) use status::{queue_runtime_status, queue_transfer_status};

mod expiry;
mod status;

pub(super) const TRANSFER_PORT: u16 = 8081;
pub(super) const MAX_AUTH_FAILURES: u8 = 5;
pub(super) const MAX_HEADER_BYTES: usize = 16 * 1024;
#[cfg(not(test))]
pub(super) const IO_TIMEOUT: Duration = Duration::from_secs(5);
#[cfg(test)]
pub(super) const IO_TIMEOUT: Duration = crate::test_hang_guard::TEST_HANG_GUARD;
pub(super) const REQUEST_HEAD_DEADLINE: Duration = Duration::from_secs(10);
const TRANSFER_LIFETIME: Duration = Duration::from_secs(15 * 60);
pub(super) const RESTORE_CONFIRM_LIFETIME: Duration = Duration::from_secs(2 * 60);
pub(super) const ACCEPT_POLL: Duration = Duration::from_millis(25);

/// The last backup or upload ended while `Stop service?` was showing: nothing runs any more and
/// the user already asked to stop, so the service stops as Stop with nothing running does. An
/// upload that staged a restore leaves the question to `Restore backup?` instead.
pub(super) fn stop_if_asked_and_idle(inner: &TransferInner) {
    let _open_guard = inner.open_lock.lock().ok();
    let pending = inner.state.lock().ok().and_then(|mut state| {
        let staged = matches!(state.restore, RestoreState::Pending(_));
        let in_flight = state.request_in_flight.is_some();
        let session = state.session.as_mut()?;
        if !session.stop_asked || in_flight {
            return None;
        }
        if staged {
            session.stop_asked = false;
            return None;
        }
        expiry::revoke_locked(inner, &mut state)
    });
    if let Some(pending) = pending {
        super::remove_stage(&pending.staged);
    }
}

impl UserDataTransferService {
    #[cfg(test)]
    pub(crate) fn start(&self) -> Result<(), String> {
        self.start_session(None)
            .map(|_| ())
            .map_err(OpenError::message)
    }

    pub(crate) fn open(&self, request: &RuntimePlatformRequest) -> HostMessage {
        match self.start_session(Some(request)) {
            Ok(status) => identified_transfer_status(status, request),
            Err(OpenError::Unavailable(error)) => HostMessage::RuntimeResult {
                result: RuntimeStoreResult::RuntimeFailure {
                    error: request.unavailable_facts(error),
                },
            },
            Err(OpenError::Failed(error)) => HostMessage::RuntimeResult {
                result: request.failure_result(error),
            },
        }
    }

    /// Stop service. While a backup or upload runs it asks first, as an export asks to stop
    /// playback: Main stops the service and cuts the transfer, Back keeps both.
    pub(crate) fn close(&self, request: &RuntimePlatformRequest) -> HostMessage {
        let _open_guard = self.inner.open_lock.lock().ok();
        if let Some(question) = self.ask_before_stopping(request) {
            return identified_transfer_status(question, request);
        }
        self.end_session();
        identified_transfer_status(transfer_closed_status(), request)
    }

    fn ask_before_stopping(
        &self,
        request: &RuntimePlatformRequest,
    ) -> Option<RuntimeUserDataTransferStatus> {
        let mut state = self.inner.state.lock().ok()?;
        let transferring = state.request_in_flight.is_some();
        let session = state.session.as_mut()?;
        if !transferring || session.stop_asked {
            return None;
        }
        session.stop_asked = true;
        state.request_identity = Some(request.into());
        transfer_status_for_state(&state, Instant::now())
    }

    /// Answers the Stop service question: `approved` stops the service, else the card returns.
    fn answer_stop(&self, approved: bool) -> bool {
        {
            let Ok(mut state) = self.inner.state.lock() else {
                return false;
            };
            let Some(session) = state.session.as_mut().filter(|session| session.stop_asked) else {
                return false;
            };
            session.stop_asked = false;
            if !approved {
                queue_transfer_status(&mut state);
                return true;
            }
        }
        let _open_guard = self.inner.open_lock.lock().ok();
        self.revoke();
        self.join_restore_worker();
        true
    }

    pub(super) fn start_session(
        &self,
        request: Option<&RuntimePlatformRequest>,
    ) -> Result<RuntimeUserDataTransferStatus, OpenError> {
        let _open_guard = self
            .inner
            .open_lock
            .lock()
            .map_err(|_| OpenError::Failed("user-data transfer state is unavailable".into()))?;
        self.expire_if_needed_locked();
        if let Some(status) = self.active_status(request) {
            return Ok(status);
        }
        let network = self.resolve_network()?;
        self.join_finished_server()?;
        let listener = TcpListener::bind(self.inner.config.bind).map_err(|error| {
            OpenError::Failed(format!("user-data transfer listener unavailable: {error}"))
        })?;
        listener.set_nonblocking(true).map_err(|error| {
            OpenError::Failed(format!("user-data transfer listener setup failed: {error}"))
        })?;
        let endpoint = listener.local_addr().map_err(|error| {
            OpenError::Failed(format!(
                "user-data transfer listener address unavailable: {error}"
            ))
        })?;
        let code = random_code(&self.inner.random).map_err(OpenError::Failed)?;
        self.inner.stop.store(false, Ordering::Release);
        {
            let mut state = self
                .inner
                .state
                .lock()
                .map_err(lock_error)
                .map_err(OpenError::Failed)?;
            state.session = Some(OpenSession {
                code,
                endpoint,
                network,
                expires_at: Instant::now() + TRANSFER_LIFETIME,
                auth_failures: 0,
                stop_asked: false,
            });
            state.request_identity = request.map(TransferIdentity::from);
            if !matches!(state.restore, RestoreState::Restoring { .. }) {
                state.restore = RestoreState::None;
            }
        }
        let inner = self.inner.clone();
        let join = thread::Builder::new()
            .name("octessera-user-data-transfer".into())
            .spawn(move || http::run_server(inner, listener))
            .map_err(|error| {
                self.stop();
                OpenError::Failed(format!(
                    "user-data transfer server failed to start: {error}"
                ))
            })?;
        *self
            .inner
            .server
            .lock()
            .map_err(lock_error)
            .map_err(OpenError::Failed)? = Some(join);
        self.active_status(request)
            .ok_or_else(|| OpenError::Failed("user-data transfer session disappeared".into()))
    }

    pub(crate) fn stop(&self) {
        self.end_session();
        self.join_server();
    }

    fn end_session(&self) {
        self.inner.stop.store(true, Ordering::Release);
        let pending = self
            .inner
            .state
            .lock()
            .ok()
            .and_then(|mut state| end_session_state(&mut state));
        if let Some(pending) = pending {
            super::remove_stage(&pending.staged);
        }
        self.join_restore_worker();
    }

    pub(crate) fn set_restore_preflight(&self, preflight: RestorePreflight) {
        if let Ok(mut current) = self.inner.restore_preflight.lock() {
            *current = Some(preflight);
        }
    }

    pub(crate) fn store_write_barrier(&self) -> StoreWriteBarrier {
        self.inner.store_write_barrier.clone()
    }

    /// Main or Back answers the question on the card the display last drew, `drawn`.
    pub(crate) fn handle_physical_input(
        &self,
        input: &serde_json::Value,
        drawn: Option<RuntimeUserDataTransferPhase>,
    ) -> bool {
        match input.get("type").and_then(serde_json::Value::as_str) {
            Some("encoder_press")
                if input.get("id").and_then(serde_json::Value::as_str) == Some("main") =>
            {
                if self.answer_drawn_question(drawn, true) {
                    return false;
                }
            }
            Some("button_a") if input.get("pressed") == Some(&serde_json::Value::Bool(true)) => {
                if self.answer_drawn_question(drawn, false) {
                    return false;
                }
            }
            _ => return self.input_allowed(),
        }
        self.input_allowed()
    }

    /// While the drawn card still shows a question the service has moved on from, such as
    /// `Stop service?` just as a staged upload swaps it for `Restore backup?`, the press answers
    /// nothing and is used up.
    fn answer_drawn_question(
        &self,
        drawn: Option<RuntimeUserDataTransferPhase>,
        approved: bool,
    ) -> bool {
        match drawn {
            Some(RuntimeUserDataTransferPhase::ConfirmRestore) => {
                self.confirm_pending_restore(approved);
            }
            Some(RuntimeUserDataTransferPhase::ConfirmExport) => {
                self.answer_export(approved);
            }
            Some(RuntimeUserDataTransferPhase::ConfirmStop) => {
                self.answer_stop(approved);
            }
            _ => return false,
        }
        true
    }

    fn input_allowed(&self) -> bool {
        let restoring = self
            .inner
            .state
            .lock()
            .map(|state| matches!(&state.restore, RestoreState::Restoring { .. }))
            .unwrap_or(true);
        !restoring
    }

    #[cfg(test)]
    pub(crate) fn store_lock(&self) -> Arc<Mutex<()>> {
        self.inner.store_lock.clone()
    }

    #[cfg(test)]
    pub(crate) fn test_endpoint(&self) -> Option<SocketAddr> {
        Some(self.inner.state.lock().ok()?.session.as_ref()?.endpoint)
    }

    /// Ends the session's lifetime now, as its deadline passing does.
    #[cfg(test)]
    pub(crate) fn test_end_lifetime(&self) {
        if let Some(session) = self.inner.state.lock().unwrap().session.as_mut() {
            session.expires_at = Instant::now();
        }
    }

    /// Ends the session's lifetime and the running request's time now, as both running out do.
    #[cfg(test)]
    pub(crate) fn test_end_transfer_time(&self) {
        let mut state = self.inner.state.lock().unwrap();
        if let Some(session) = state.session.as_mut() {
            session.expires_at = Instant::now();
        }
        state.request_in_flight = None;
    }

    /// The question the card shows for where the service is now, as the display draws it before
    /// anyone can press Main or Back on it.
    #[cfg(test)]
    pub(crate) fn test_card_question(&self) -> Option<RuntimeUserDataTransferPhase> {
        let state = self.inner.state.lock().unwrap();
        transfer_status_for_state(&state, Instant::now())
            .map(|status| status.phase)
            .filter(RuntimeUserDataTransferPhase::is_confirmation)
    }

    /// Main or Back on the card the display drew for where the service is now.
    #[cfg(test)]
    pub(crate) fn test_press(&self, input: &serde_json::Value) -> bool {
        self.handle_physical_input(input, self.test_card_question())
    }

    #[cfg(test)]
    pub(crate) fn test_code(&self) -> Option<String> {
        Some(self.inner.state.lock().ok()?.session.as_ref()?.code.clone())
    }

    /// The open session's status. Opening a session kept past its deadline by a running transfer
    /// gives it a new lifetime, as opening an ended one does, so its card offers a code that
    /// works. The code stays, since a running upload must still match it when it ends.
    fn active_status(
        &self,
        request: Option<&RuntimePlatformRequest>,
    ) -> Option<RuntimeUserDataTransferStatus> {
        let now = Instant::now();
        let mut state = self.inner.state.lock().ok()?;
        let past_deadline = deadline_passed(&state, now);
        if past_deadline && !outlives_deadline(&state, now) {
            return None;
        }
        let session = state.session.as_mut()?;
        if past_deadline {
            session.expires_at = now + TRANSFER_LIFETIME;
        }
        if let Some(request) = request {
            state.request_identity = Some(request.into());
        }
        transfer_status_for_state(&state, now)
    }

    fn resolve_network(&self) -> Result<RegularWlan0Ipv4, OpenError> {
        match self.inner.config.network {
            TransferNetworkSource::RegularWlan0 => {
                regular_wlan0_ipv4().map_err(OpenError::Unavailable)
            }
            #[cfg(test)]
            TransferNetworkSource::Fixed(network) => Ok(network),
            #[cfg(test)]
            TransferNetworkSource::Unavailable => Err(OpenError::Unavailable(
                "regular wlan0 IPv4 address is unavailable".into(),
            )),
        }
    }

    pub(super) fn join_restore_worker(&self) {
        if let Ok(mut worker) = self.inner.restore_worker.lock() {
            if let Some(join) = worker.take() {
                let _ = join.join();
            }
        }
    }

    fn join_finished_server(&self) -> Result<(), OpenError> {
        let mut server = self
            .inner
            .server
            .lock()
            .map_err(lock_error)
            .map_err(OpenError::Failed)?;
        let deadline = Instant::now() + 2 * ACCEPT_POLL;
        while server.as_ref().is_some_and(|join| !join.is_finished()) {
            if Instant::now() >= deadline {
                return Err(OpenError::Unavailable(
                    "Still closing, try again in a moment".into(),
                ));
            }
            thread::sleep(Duration::from_millis(5));
        }
        if let Some(join) = server.take() {
            let _ = join.join();
        }
        Ok(())
    }

    fn join_server(&self) {
        if let Ok(mut server) = self.inner.server.lock() {
            if let Some(join) = server.take() {
                let _ = join.join();
            }
        }
    }
}

#[derive(Debug)]
pub(super) enum OpenError {
    Unavailable(String),
    Failed(String),
}

impl OpenError {
    #[cfg(test)]
    fn message(self) -> String {
        match self {
            Self::Unavailable(message) | Self::Failed(message) => message,
        }
    }
}

fn random_code(random: &RandomSource) -> Result<String, String> {
    random_alphabet_code(random, USER_DATA_TRANSFER_CODE_LENGTH)
}

fn lock_error<T>(_error: std::sync::PoisonError<T>) -> String {
    "user-data transfer state is unavailable".into()
}

impl Drop for UserDataTransferService {
    fn drop(&mut self) {
        if Arc::strong_count(&self.inner) == 1 {
            self.stop();
        }
    }
}
