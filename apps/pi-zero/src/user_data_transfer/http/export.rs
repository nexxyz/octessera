//! The backup download: the export plan, its archive streamed to the client, and its warnings.

use super::super::http_protocol::{self, refuse, respond_json, response_header};
use super::super::*;
use crate::user_data_archive::{self, ExportPlan, MediaFile};
use serde_json::json;
use std::io::{self, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub(super) fn handle_export(
    inner: &Arc<TransferInner>,
    stream: &mut TcpStream,
    query: Option<&str>,
) {
    let include_media = match query {
        None => false,
        Some("media=1" | "includeMedia=1" | "includeMedia=true") => true,
        Some(_) => {
            refuse(stream, 400, "invalid_query");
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
        respond_json(
            stream,
            refusal.status,
            &json!({"error": refusal.code, "detail": refusal.detail}),
        );
    }
}

fn serve_export(inner: &Arc<TransferInner>, stream: &mut TcpStream, include_media: bool) {
    let plan = match user_export_plan(inner, include_media, || {
        user_data_archive::export_media(inner.dirs())
    }) {
        Ok(plan) => plan,
        Err((status, detail)) => {
            respond_json(
                stream,
                status,
                &json!({"error": "export_unavailable", "detail": detail}),
            );
            return;
        }
    };
    let length = match user_data_archive::archive_len(&plan) {
        Ok(length) => length,
        Err(detail) => {
            respond_json(
                stream,
                409,
                &json!({"error": "export_too_large", "detail": detail}),
            );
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

/// Holds the store lock only while the documents are read: hashing the media can take tens of
/// seconds, and the runtime takes the same lock to load a patch. Fails with the HTTP status and
/// the reason, which the response carries.
pub(super) fn user_export_plan(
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
