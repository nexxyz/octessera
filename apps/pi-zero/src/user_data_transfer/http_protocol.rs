use super::{IO_TIMEOUT, MAX_HEADER_BYTES};
use crate::user_data_archive::{io_error, ArchiveError};
use std::fs::File;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub(super) struct HttpRequest {
    pub(super) method: String,
    pub(super) path: String,
    pub(super) query: Option<String>,
    pub(super) headers: std::collections::BTreeMap<String, String>,
    pub(super) content_length: Option<u64>,
}

pub(super) fn read_request(
    stream: &mut TcpStream,
    head_deadline: Duration,
) -> Result<HttpRequest, String> {
    let deadline = Instant::now() + head_deadline;
    let mut bytes = Vec::with_capacity(1024);
    let mut chunk = [0; 1];
    let header_end = loop {
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .filter(|remaining| !remaining.is_zero())
            .ok_or_else(|| "request headers took too long".to_string())?;
        stream
            .set_read_timeout(Some(remaining.min(IO_TIMEOUT)))
            .map_err(io_error)?;
        let read = stream.read(&mut chunk).map_err(io_error)?;
        if read == 0 {
            return Err("request ended before headers".into());
        }
        bytes.extend_from_slice(&chunk[..read]);
        if bytes.len() > MAX_HEADER_BYTES {
            return Err("request headers are too large".into());
        }
        if let Some(index) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            break index + 4;
        }
    };
    stream
        .set_read_timeout(Some(IO_TIMEOUT))
        .map_err(io_error)?;
    let header_text = std::str::from_utf8(&bytes[..header_end]).map_err(|_| "invalid headers")?;
    let mut lines = header_text.split("\r\n");
    let request_line = lines
        .next()
        .ok_or_else(|| "missing request line".to_string())?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next().ok_or_else(|| "missing method".to_string())?;
    let target = parts.next().ok_or_else(|| "missing target".to_string())?;
    if parts.next() != Some("HTTP/1.1") {
        return Err("unsupported HTTP version".into());
    }
    let (path, query) = target
        .split_once('?')
        .map_or((target, None), |(path, query)| {
            (path, Some(query.to_string()))
        });
    let mut headers = std::collections::BTreeMap::new();
    for line in lines.filter(|line| !line.is_empty()) {
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| "invalid header".to_string())?;
        let name = name.to_ascii_lowercase();
        if headers.contains_key(&name) {
            return Err("duplicate header".into());
        }
        headers.insert(name, value.trim().to_string());
    }
    let content_length = headers
        .get("content-length")
        .map(|value| {
            value
                .parse::<u64>()
                .map_err(|_| "invalid content length".to_string())
        })
        .transpose()?;
    if headers.contains_key("transfer-encoding") {
        return Err("chunked requests are not supported".into());
    }
    Ok(HttpRequest {
        method: method.into(),
        path: path.into(),
        query,
        headers,
        content_length,
    })
}

/// Copies `length` body bytes to `file`, giving up when the transfer closes, which its deadline
/// does too, checked after every read however little it brought.
pub(super) fn copy_request_body(
    stream: &mut TcpStream,
    file: &mut File,
    mut length: u64,
    stop: &AtomicBool,
) -> Result<(), ArchiveError> {
    let mut buffer = [0; 16 * 1024];
    while length > 0 {
        if stop.load(Ordering::Acquire) {
            return Err("user-data transfer closed".into());
        }
        let amount = (length as usize).min(buffer.len());
        let read = match stream.read(&mut buffer[..amount]) {
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            read => read.map_err(io_error)?,
        };
        if read == 0 {
            return Err(io_error(std::io::ErrorKind::UnexpectedEof.into()));
        }
        file.write_all(&buffer[..read]).map_err(io_error)?;
        length -= read as u64;
    }
    Ok(())
}

pub(super) fn respond(stream: &mut TcpStream, status: u16, content_type: &str, body: &[u8]) {
    let header = response_header(status, content_type, body.len() as u64, None);
    let _ = stream.write_all(&header);
    let _ = stream.write_all(body);
}

pub(super) fn respond_json(stream: &mut TcpStream, status: u16, body: &serde_json::Value) {
    respond(
        stream,
        status,
        "application/json",
        body.to_string().as_bytes(),
    );
}

pub(super) fn refuse(stream: &mut TcpStream, status: u16, error: &str) {
    respond_json(stream, status, &serde_json::json!({ "error": error }));
}

pub(super) fn response_header(
    status: u16,
    content_type: &str,
    length: u64,
    filename: Option<&str>,
) -> Vec<u8> {
    let reason = match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        405 => "Method Not Allowed",
        409 => "Conflict",
        410 => "Gone",
        411 => "Length Required",
        413 => "Payload Too Large",
        503 => "Service Unavailable",
        507 => "Insufficient Storage",
        _ => "Error",
    };
    let disposition = filename
        .map(|filename| format!("Content-Disposition: attachment; filename=\"{filename}\"\r\n"))
        .unwrap_or_default();
    format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {length}\r\n{disposition}Connection: close\r\n\r\n"
    )
    .into_bytes()
}

/// Whether the client hung up: a peek reads end-of-stream or an error. A peek that would block
/// means the client is still there. On Unix the peek is a `recv` with its own non-blocking flag,
/// so the socket's mode never changes under the writer.
#[cfg(unix)]
pub(super) fn peer_closed(stream: &TcpStream) -> bool {
    use std::os::fd::AsRawFd;
    let mut byte = 0_u8;
    // SAFETY: the buffer is one valid byte and the descriptor belongs to `stream`.
    let read = unsafe {
        libc::recv(
            stream.as_raw_fd(),
            (&mut byte as *mut u8).cast(),
            1,
            libc::MSG_PEEK | libc::MSG_DONTWAIT,
        )
    };
    read == 0
        || (read < 0 && std::io::Error::last_os_error().kind() != std::io::ErrorKind::WouldBlock)
}

#[cfg(not(unix))]
pub(super) fn peer_closed(stream: &TcpStream) -> bool {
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
