use super::http_protocol::{read_request, respond};
use super::session::{deadline_passed, stop_if_asked_and_idle};
use super::*;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread;

mod export;
mod restore;
#[cfg(test)]
mod tests;

use export::handle_export;
#[cfg(test)]
use export::user_export_plan;
use restore::{handle_restore_status, handle_restore_upload};

pub(super) fn run_server(inner: Arc<TransferInner>, listener: TcpListener) {
    while !inner.stop.load(Ordering::Acquire) {
        if !inner
            .state
            .lock()
            .map(|state| state.session.is_some())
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
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") => respond(
            stream,
            200,
            "text/html; charset=utf-8",
            b"<h1>Octessera transfer</h1>",
        ),
        ("GET", "/export") => handle_export(inner, stream, request.query.as_deref()),
        ("GET", "/restore/status") => handle_restore_status(inner, stream),
        ("POST", "/restore") => handle_restore_upload(inner, stream, request.content_length),
        _ => respond(
            stream,
            405,
            "application/json",
            br#"{"error":"method_not_allowed"}"#,
        ),
    }
}

/// The authorized backup or upload in flight, which the session's deadline lets finish; it ends
/// when this drops, even on a panic. Ending while `Stop service?` is asked stops the service.
struct InFlight<'a>(&'a TransferInner);

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        let stop_asked = {
            let mut state = self
                .0
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            state.request_in_flight = None;
            state
                .session
                .as_ref()
                .is_some_and(|session| session.stop_asked)
        };
        if stop_asked {
            stop_if_asked_and_idle(self.0);
        }
    }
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
    let Some(session) = state.session.as_mut() else {
        return false;
    };
    let valid = constant_time_equal(session.code.as_bytes(), candidate.as_bytes());
    if !valid {
        session.auth_failures = session.auth_failures.saturating_add(1);
        if session.auth_failures >= MAX_AUTH_FAILURES {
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
        .and_then(|state| state.session.as_ref().map(|session| session.network))
        .is_some_and(|network| matches!(peer.ip(), IpAddr::V4(ip) if network.contains(ip)))
}

fn expected_host(inner: &Arc<TransferInner>) -> String {
    inner
        .state
        .lock()
        .ok()
        .and_then(|state| {
            state
                .session
                .as_ref()
                .map(|session| (session.endpoint, session.network))
        })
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
