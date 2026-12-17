use super::http_protocol::{copy_request_body, read_request, respond, response_header};
use super::restore_space::{
    available_space, validate_free_space, validate_upload_space, TRANSFER_TEMP_PREFIX,
};
use super::session::deadline_passed;
use super::*;
use crate::user_data_archive::{self, io_error, ArchiveError, ExportPlan, MediaFile};
use serde_json::json;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

#[cfg(test)]
mod tests;

pub(super) fn run_server(inner: Arc<TransferInner>, listener: TcpListener) {
    while !inner.stop.load(Ordering::Acquire) {
        if !inner
            .state
            .lock()
            .map(|state| state.active)
            .unwrap_or(false)
        {
            break;
        }
        match listener.accept() {
            Ok((mut stream, peer)) => {
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
                let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
                if !peer_allowed(&inner, peer) {
                    respond(
                        &mut stream,
                        403,
                        "application/json",
                        br#"{"error":"local_origin_required"}"#,
                    );
                    continue;
                }
                handle_connection(&inner, &mut stream);
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(ACCEPT_POLL);
            }
            Err(_) => break,
        }
    }
}

fn handle_connection(inner: &Arc<TransferInner>, stream: &mut TcpStream) {
    let request = match read_request(stream, REQUEST_HEAD_DEADLINE) {
        Ok(request) => request,
        Err(_) => {
            respond(
                stream,
                400,
                "application/json",
                br#"{"error":"bad_request"}"#,
            );
            return;
        }
    };
    if inner
        .state
        .lock()
        .map_or(true, |state| deadline_passed(&state, Instant::now()))
    {
        respond(
            stream,
            410,
            "application/json",
            br#"{"error":"session_expired"}"#,
        );
        return;
    }
    if request.headers.get("host") != Some(&expected_host(inner))
        || request
            .headers
            .get("origin")
            .is_some_and(|origin| origin != &format!("http://{}", expected_host(inner)))
    {
        respond(
            stream,
            403,
            "application/json",
            br#"{"error":"local_origin_required"}"#,
        );
        return;
    }
    if request.path != "/" && !authorized(inner, request.headers.get("x-octessera-transfer-code")) {
        respond(
            stream,
            401,
            "application/json",
            br#"{"error":"unauthorized"}"#,
        );
        return;
    }
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") => respond(
            stream,
            200,
            "text/html; charset=utf-8",
            b"<h1>Octessera transfer</h1>",
        ),
        ("GET", "/export") => in_flight(inner, || {
            handle_export(inner, stream, request.query.as_deref())
        }),
        ("GET", "/restore/status") => handle_restore_status(inner, stream),
        ("POST", "/restore") => in_flight(inner, || {
            handle_restore_upload(inner, stream, request.content_length)
        }),
        _ => respond(
            stream,
            405,
            "application/json",
            br#"{"error":"method_not_allowed"}"#,
        ),
    }
}

/// Runs an authorized backup or upload as the request in flight, which the session's deadline
/// lets finish.
fn in_flight(inner: &TransferInner, serve: impl FnOnce()) {
    if let Ok(mut state) = inner.state.lock() {
        state.request_in_flight = Some(Instant::now());
    }
    serve();
    if let Ok(mut state) = inner.state.lock() {
        state.request_in_flight = None;
    }
}

fn handle_export(inner: &Arc<TransferInner>, stream: &mut TcpStream, query: Option<&str>) {
    let include_media = match query {
        None => false,
        Some("media=1" | "includeMedia=1" | "includeMedia=true") => true,
        Some(_) => {
            respond(
                stream,
                400,
                "application/json",
                br#"{"error":"invalid_query"}"#,
            );
            return;
        }
    };
    let watcher = stream.try_clone().ok();
    let client_gone = || watcher.as_ref().is_some_and(http_protocol::peer_closed);
    if let Err(refusal) = export_gate::run_export(
        inner,
        crate::audio_priority::BoardProcessMemory,
        &client_gone,
        || serve_export(inner, stream, include_media),
    ) {
        let body = json!({"error": refusal.code, "detail": refusal.detail});
        respond(
            stream,
            refusal.status,
            "application/json",
            body.to_string().as_bytes(),
        );
    }
}

fn serve_export(inner: &Arc<TransferInner>, stream: &mut TcpStream, include_media: bool) {
    let plan = match user_export_plan(inner, include_media, || {
        user_data_archive::export_media(
            &inner.samples_dir,
            &inner.recordings_dir,
            &inner.screen_recordings_dir,
        )
    }) {
        Ok(plan) => plan,
        Err((status, detail)) => {
            let body = json!({"error": "export_unavailable", "detail": detail});
            respond(
                stream,
                status,
                "application/json",
                body.to_string().as_bytes(),
            );
            return;
        }
    };
    let length = match user_data_archive::archive_len(&plan) {
        Ok(length) => length,
        Err(detail) => {
            let body = json!({"error": "export_too_large", "detail": detail});
            respond(stream, 409, "application/json", body.to_string().as_bytes());
            return;
        }
    };
    let mut header = response_header(
        200,
        "application/octet-stream",
        length,
        Some("octessera-user-data.oct"),
    );
    let blank_line = header.len() - 2;
    for warning in &plan.warnings {
        eprintln!("User-data export: {warning}");
        let printable = warning
            .chars()
            .map(|c| {
                if c.is_ascii_graphic() || c == ' ' {
                    c
                } else {
                    '?'
                }
            })
            .collect::<String>();
        let line = format!("X-Octessera-Export-Warning: {printable}\r\n");
        header.splice(blank_line..blank_line, line.into_bytes());
    }
    let skipped = plan.warnings.len();
    if skipped > 0 {
        if let Ok(mut state) = inner.state.lock() {
            let noun = if skipped == 1 { "item" } else { "items" };
            queue_runtime_status(
                &mut state,
                RuntimeStoreResult::UserDataExportStatus {
                    message: format!("Export: {skipped} {noun} skipped"),
                },
            );
        }
    }
    if stream.write_all(&header).is_err() {
        return;
    }
    let _ = user_data_archive::write_archive(
        &plan,
        &mut StoppableStream {
            stream,
            stop: &inner.stop,
        },
    );
}

struct StoppableStream<'a> {
    stream: &'a mut TcpStream,
    stop: &'a AtomicBool,
}

impl Write for StoppableStream<'_> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        if self.stop.load(Ordering::Acquire) {
            return Err(io::Error::other("user-data transfer closed"));
        }
        self.stream.write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

fn handle_restore_status(inner: &Arc<TransferInner>, stream: &mut TcpStream) {
    let status = inner
        .state
        .lock()
        .ok()
        .map(|state| match &state.restore {
            RestoreState::None => json!({"status":"idle"}),
            RestoreState::Pending(pending) => {
                json!({"status":"confirmation_required","session":pending.session})
            }
            RestoreState::Restoring { session } => {
                json!({"status":"restoring","session":session})
            }
            RestoreState::Finished { session, status } => {
                json!({"status":status,"session":session})
            }
        })
        .unwrap_or_else(|| json!({"status":"unavailable"}));
    let body =
        serde_json::to_vec(&status).unwrap_or_else(|_| b"{\"status\":\"unavailable\"}".to_vec());
    respond(stream, 200, "application/json", &body);
}

fn handle_restore_upload(inner: &Arc<TransferInner>, stream: &mut TcpStream, length: Option<u64>) {
    let Some(length) = length else {
        respond(
            stream,
            411,
            "application/json",
            br#"{"error":"content_length_required"}"#,
        );
        return;
    };
    if length == 0 || length > user_data_archive::max_archive_bytes() {
        respond(
            stream,
            413,
            "application/json",
            br#"{"error":"upload_too_large"}"#,
        );
        return;
    }
    let Some(transfer_code) = restore_slot_code(inner) else {
        respond(
            stream,
            409,
            "application/json",
            br#"{"error":"restore_not_available"}"#,
        );
        return;
    };
    let session = match random_session(&inner.random) {
        Ok(session) => session,
        Err(_) => {
            respond(
                stream,
                503,
                "application/json",
                br#"{"error":"random_unavailable"}"#,
            );
            return;
        }
    };
    let upload_path = inner
        .store_dir
        .join(format!("{TRANSFER_TEMP_PREFIX}upload-{session}"));
    let stage_root = inner
        .store_dir
        .join(format!("{TRANSFER_TEMP_PREFIX}stage-{session}"));
    let result = (|| {
        fs::create_dir_all(&inner.store_dir).map_err(io_error)?;
        validate_upload_space(available_space(&inner.store_dir), length)
            .map_err(|_| ArchiveError::StorageFull)?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&upload_path)
            .map_err(io_error)?;
        copy_request_body(stream, &mut file, length, &inner.stop)?;
        file.sync_all().map_err(io_error)?;
        let _staging = inner
            .stage_gate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        user_data_archive::stage_archive(&upload_path, &stage_root)
    })();
    let _ = fs::remove_file(&upload_path);
    let staged = match result {
        Ok(staged) => staged,
        Err(ArchiveError::StorageFull) => {
            let _ = fs::remove_dir_all(&stage_root);
            respond(
                stream,
                507,
                "application/json",
                br#"{"error":"insufficient_space"}"#,
            );
            return;
        }
        Err(_) => {
            let _ = fs::remove_dir_all(&stage_root);
            respond(
                stream,
                400,
                "application/json",
                br#"{"error":"invalid_archive"}"#,
            );
            return;
        }
    };
    if validate_free_space(
        &crate::user_data_restore::LiveFilesystems,
        &inner.store_dir,
        &inner.samples_dir,
        &inner.recordings_dir,
        &inner.screen_recordings_dir,
        length,
    )
    .is_err()
    {
        super::remove_stage(&staged);
        respond(
            stream,
            507,
            "application/json",
            br#"{"error":"insufficient_space"}"#,
        );
        return;
    }
    let response = {
        let Ok(mut state) = inner.state.lock() else {
            super::remove_stage(&staged);
            respond(
                stream,
                503,
                "application/json",
                br#"{"error":"unavailable"}"#,
            );
            return;
        };
        if inner.stop.load(Ordering::Acquire)
            || !state.active
            || state.code.as_ref() != Some(&transfer_code)
        {
            drop(state);
            super::remove_stage(&staged);
            respond(
                stream,
                410,
                "application/json",
                br#"{"error":"transfer_closed"}"#,
            );
            return;
        }
        state.restore = RestoreState::Pending(Box::new(PendingRestore {
            session: session.clone(),
            staged,
            expires_at: Instant::now() + RESTORE_CONFIRM_LIFETIME,
        }));
        super::queue_transfer_status(&mut state);
        json!({"status":"confirmation_required","session":session})
    };
    let body =
        serde_json::to_vec(&response).unwrap_or_else(|_| b"{\"error\":\"unavailable\"}".to_vec());
    respond(stream, 202, "application/json", &body);
}

fn restore_slot_code(inner: &Arc<TransferInner>) -> Option<String> {
    let state = inner.state.lock().ok()?;
    let available = state.active
        && matches!(
            &state.restore,
            RestoreState::None | RestoreState::Finished { .. }
        );
    available.then(|| state.code.clone()).flatten()
}

/// Holds the store lock only while the documents are read: hashing the media can take tens of
/// seconds, and the runtime takes the same lock to load a patch. Fails with the HTTP status and
/// the reason, which the response carries.
fn user_export_plan(
    inner: &Arc<TransferInner>,
    include_media: bool,
    collect_media: impl FnOnce() -> Result<Vec<MediaFile>, String>,
) -> Result<ExportPlan, (u16, String)> {
    let documents = {
        let _store_guard = inner
            .store_lock
            .lock()
            .map_err(|_| (503_u16, "the store is busy".to_string()))?;
        user_data_archive::read_export_documents(&inner.store_dir)
            .map_err(|error| (409_u16, error))?
    };
    let media = if include_media {
        collect_media().map_err(|error| (409_u16, error))?
    } else {
        Vec::new()
    };
    user_data_archive::plan_export(documents, include_media, media)
        .map_err(|error| (409_u16, error))
}

/// Only a wrong code counts toward revocation; a browser's own requests, such as its favicon
/// fetch, carry no code at all.
fn authorized(inner: &Arc<TransferInner>, candidate: Option<&String>) -> bool {
    let Some(candidate) = candidate else {
        return false;
    };
    let Ok(mut state) = inner.state.lock() else {
        return false;
    };
    if deadline_passed(&state, Instant::now()) {
        return false;
    }
    let valid = match (state.active, state.code.as_deref()) {
        (true, Some(expected)) => constant_time_equal(expected.as_bytes(), candidate.as_bytes()),
        _ => false,
    };
    if !valid {
        state.auth_failures = state.auth_failures.saturating_add(1);
        if state.auth_failures >= MAX_AUTH_FAILURES {
            drop(state);
            if let Some(pending) = super::revoke_inner(inner) {
                super::remove_stage(&pending.staged);
            }
            return false;
        }
    }
    valid
}

fn peer_allowed(inner: &Arc<TransferInner>, peer: SocketAddr) -> bool {
    if inner.config.loopback_peer {
        return peer.ip() == IpAddr::V4(Ipv4Addr::LOCALHOST);
    }
    inner
        .state
        .lock()
        .ok()
        .and_then(|state| state.network)
        .is_some_and(|network| matches!(peer.ip(), IpAddr::V4(ip) if network.contains(ip)))
}

fn expected_host(inner: &Arc<TransferInner>) -> String {
    inner
        .state
        .lock()
        .ok()
        .and_then(|state| state.endpoint.zip(state.network))
        .map(|(endpoint, network)| format!("{}:{}", network.address, endpoint.port()))
        .unwrap_or_else(|| format!("0.0.0.0:{TRANSFER_PORT}"))
}

fn random_session(random: &RandomSource) -> Result<String, String> {
    random_alphabet_code(random, 16)
}

fn constant_time_equal(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    left.iter()
        .zip(right)
        .fold(0_u8, |difference, (left, right)| {
            difference | (left ^ right)
        })
        == 0
}
