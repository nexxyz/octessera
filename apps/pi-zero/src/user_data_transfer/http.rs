use super::http_protocol::{copy_request_body, read_request, respond};
use super::restore_space::{
    available_space, validate_free_space, validate_upload_space, TRANSFER_TEMP_PREFIX,
};
use super::session::{deadline_passed, MAX_TRANSFER_TIME};
use super::*;
use crate::user_data_archive::{self, io_error, ArchiveError};
use serde_json::json;
use std::fs::{self, OpenOptions};
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread;

mod export;
#[cfg(test)]
mod tests;

use export::handle_export;
#[cfg(test)]
use export::user_export_plan;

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
    let transfer = matches!(
        (request.method.as_str(), request.path.as_str()),
        ("GET", "/export") | ("POST", "/restore")
    );
    let code = request.headers.get("x-octessera-transfer-code");
    if request.path != "/" && !authorized(inner, code, transfer) {
        respond(
            stream,
            401,
            "application/json",
            br#"{"error":"unauthorized"}"#,
        );
        return;
    }
    let _in_flight = transfer.then_some(InFlight(inner));
    let until = Instant::now() + MAX_TRANSFER_TIME;
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") => respond(
            stream,
            200,
            "text/html; charset=utf-8",
            b"<h1>Octessera transfer</h1>",
        ),
        ("GET", "/export") => handle_export(inner, stream, request.query.as_deref(), until),
        ("GET", "/restore/status") => handle_restore_status(inner, stream),
        ("POST", "/restore") => handle_restore_upload(inner, stream, request.content_length, until),
        _ => respond(
            stream,
            405,
            "application/json",
            br#"{"error":"method_not_allowed"}"#,
        ),
    }
}

/// The authorized backup or upload in flight, which the session's deadline lets finish; it ends
/// when this drops, even on a panic.
struct InFlight<'a>(&'a TransferInner);

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        let mut state = self
            .0
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.request_in_flight = None;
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

fn handle_restore_upload(
    inner: &Arc<TransferInner>,
    stream: &mut TcpStream,
    length: Option<u64>,
    until: Instant,
) {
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
        copy_request_body(stream, &mut file, length, &inner.stop, until)?;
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

/// Only a wrong code counts toward revocation; a browser's own requests, such as its favicon
/// fetch, carry no code at all. An authorized `transfer` starts as the request in flight under
/// the same lock, so the deadline cannot pass between the two.
fn authorized(inner: &Arc<TransferInner>, candidate: Option<&String>, transfer: bool) -> bool {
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
    if valid && transfer {
        state.request_in_flight = Some(Instant::now());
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
