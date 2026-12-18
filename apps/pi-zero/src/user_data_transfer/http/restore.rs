//! The restore upload and its status: the uploaded bundle staged for the player to confirm.

use super::super::http_protocol::{copy_request_body, respond};
use super::super::restore_space::{
    available_space, validate_free_space, validate_upload_space, TRANSFER_TEMP_PREFIX,
};
use super::super::*;
use super::random_session;
use crate::user_data_archive::{self, io_error, ArchiveError};
use serde_json::json;
use std::fs::{self, OpenOptions};
use std::net::TcpStream;
use std::sync::Arc;

pub(super) fn handle_restore_status(inner: &Arc<TransferInner>, stream: &mut TcpStream) {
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
            RestoreState::Finished { session, outcome } => {
                json!({"status":outcome.wire_name(),"session":session})
            }
        })
        .unwrap_or_else(|| json!({"status":"unavailable"}));
    let body =
        serde_json::to_vec(&status).unwrap_or_else(|_| b"{\"status\":\"unavailable\"}".to_vec());
    respond(stream, 200, "application/json", &body);
}

pub(super) fn handle_restore_upload(
    inner: &Arc<TransferInner>,
    stream: &mut TcpStream,
    length: Option<u64>,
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
            || state
                .session
                .as_ref()
                .is_none_or(|session| session.code != transfer_code)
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
    let available = matches!(
        &state.restore,
        RestoreState::None | RestoreState::Finished { .. }
    );
    available
        .then(|| state.session.as_ref().map(|session| session.code.clone()))
        .flatten()
}
