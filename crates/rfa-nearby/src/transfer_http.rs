//! Pure-std local Wi-Fi transfer HTTP receiver.
//!
//! A small HTTP/1.1 server for receiving files from a browser or sender app.
//! It uses only `std` networking/filesystem APIs plus `ring` for CSPRNG token
//! generation (already a dependency of this crate).
//!
//! Security and resource limits:
//! - 128-bit one-time tokens from `ring::rand::SystemRandom`, constant-time
//!   comparison, per-session expiry, single-use after a committed upload, and
//!   cancellation/replay rejection.
//! - Loopback binding by default; LAN exposure is an explicit opt-in with the
//!   actual reachable LAN address advertised instead of `127.0.0.1`.
//! - Bounded request headers, bounded request body, per-file and total upload
//!   limits, socket timeouts, and a bounded number of concurrent connections.
//! - Streaming `multipart/form-data` parsing writes each file to a unique temp
//!   file inside the canonical destination root and commits with an atomic
//!   no-overwrite hard link (rename fallback). Partial files and temp files are
//!   removed on error/cancel; the response only reports success after commit.
//! - Filenames are validated, symlink components are rejected, and paths are
//!   re-resolved against the canonical destination root at write time.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, anyhow};
use ring::rand::{SecureRandom, SystemRandom};

const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_HEADER_LINE: usize = 8 * 1024;
const MAX_HEADER_LINES: usize = 100;
const MAX_CONNECTIONS: usize = 8;
const IO_TIMEOUT: Duration = Duration::from_secs(30);
const BODY_CHUNK: usize = 64 * 1024;
const MAX_BOUNDARY_LEN: usize = 70;

fn now_micros() -> anyhow::Result<u64> {
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| anyhow!("system clock before UNIX epoch: {e}"))?;
    Ok(u64::try_from(d.as_micros()).unwrap_or(u64::MAX))
}

fn now_micros_lossy() -> u64 {
    now_micros().unwrap_or(0)
}

fn random_hex(bytes: usize) -> anyhow::Result<String> {
    let mut buf = vec![0u8; bytes];
    SystemRandom::new()
        .fill(&mut buf)
        .map_err(|_| anyhow!("OS CSPRNG unavailable"))?;
    let mut out = String::with_capacity(bytes * 2);
    for b in buf {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    Ok(out)
}

/// Constant-time byte comparison (length is not secret: tokens are fixed size).
fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

// ---------------------------------------------------------------------
// Percent-encoding helpers
// ---------------------------------------------------------------------

fn is_hex(b: u8) -> bool {
    matches!(b, b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F')
}

fn hex_val(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        b'A'..=b'F' => b - b'A' + 10,
        _ => 0,
    }
}

/// Percent-decode a UTF-8 string. Returns `None` for malformed `%` escapes or
/// invalid UTF-8 / control characters.
fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                if i + 2 >= bytes.len() || !is_hex(bytes[i + 1]) || !is_hex(bytes[i + 2]) {
                    return None;
                }
                let v = (hex_val(bytes[i + 1]) << 4) | hex_val(bytes[i + 2]);
                out.push(v);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    let text = String::from_utf8(out).ok()?;
    if text
        .chars()
        .any(|c| c.is_control() && c != '\t' && c != '\n' && c != '\r')
    {
        return None;
    }
    Some(text)
}

// ---------------------------------------------------------------------
// Token management
// ---------------------------------------------------------------------

/// A one-time transfer token with expiry and replay protection.
#[derive(Clone, Debug)]
pub struct TransferToken {
    /// Hex token value (32 hex chars = 128 bits from `ring::rand::SystemRandom`).
    pub token: String,
    generated_at: u64,
    expiry_micros: u64,
    used: bool,
    in_flight: bool,
    uploading: bool,
}

impl TransferToken {
    /// Generate a secure one-time token (default 5 minute expiry).
    pub fn new() -> anyhow::Result<Self> {
        Self::new_with_expiry(300)
    }

    /// Generate a secure one-time token with a custom expiry in seconds.
    pub fn new_with_expiry(expiry_seconds: u64) -> anyhow::Result<Self> {
        let token = random_hex(16)?;
        let generated_at = now_micros()?;
        let expiry_micros = expiry_seconds.saturating_mul(1_000_000);
        Ok(Self {
            token,
            generated_at,
            expiry_micros,
            used: false,
            in_flight: false,
            uploading: false,
        })
    }

    /// True when `now` (epoch micros) is past the token expiry.
    pub fn is_expired(&self, now: u64) -> bool {
        now > self.generated_at.saturating_add(self.expiry_micros)
    }

    /// True after a successful upload commit.
    pub fn is_used(&self) -> bool {
        self.used
    }

    /// True when the transfer was cancelled / invalidated mid-flight.
    pub fn is_in_flight(&self) -> bool {
        self.in_flight
    }

    /// True while an upload for this token is currently being processed.
    pub fn is_uploading(&self) -> bool {
        self.uploading
    }

    /// Mark the token as consumed after a successful commit.
    pub fn mark_used(&mut self) {
        self.used = true;
        self.uploading = false;
    }

    /// Invalidate the token (e.g. cancelled upload).
    pub fn mark_in_flight(&mut self) {
        self.in_flight = true;
        self.uploading = false;
    }

    /// Token string for display/URL.
    pub fn as_str(&self) -> &str {
        &self.token
    }

    /// Expiry in seconds (for display).
    pub fn expiry_seconds(&self) -> u64 {
        self.expiry_micros / 1_000_000
    }
}

// ---------------------------------------------------------------------
// Path safety
// ---------------------------------------------------------------------

/// Resolve a user-supplied relative path inside `dest_root`.
///
/// Rejects absolute paths, drive prefixes, backslashes, `.`/`..` components,
/// embedded `..` names, empty components, control characters, and any existing
/// symlink component. Canonicalizes the root and deepest existing ancestor of
/// the target so the returned path cannot escape the destination root.
pub fn sanitize_path(dest_root: &Path, user_path: &str) -> Option<PathBuf> {
    let path = user_path.trim();
    if path.is_empty() || path.starts_with('/') || path.starts_with('\\') {
        return None;
    }
    if path.contains('\0') || path.chars().any(|c| c.is_control()) {
        return None;
    }
    if path.contains('\\') {
        return None;
    }
    // Reject Windows drive prefixes like `C:foo`.
    let bytes = path.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return None;
    }
    let parts: Vec<&str> = path.split('/').collect();
    if parts.is_empty() {
        return None;
    }
    for part in &parts {
        if part.is_empty()
            || *part == "."
            || *part == ".."
            || part.contains("..")
            || part.len() > 255
        {
            return None;
        }
    }

    let root = dest_root.canonicalize().ok()?;
    if !root.is_dir() {
        return None;
    }

    // Walk each component with symlink_metadata: reject any existing symlink
    // on the path (even if it points inside the root).
    let mut current = root.clone();
    for part in &parts {
        current.push(part);
        if let Ok(meta) = fs::symlink_metadata(&current) {
            if meta.file_type().is_symlink() {
                return None;
            }
        } else if let Some(parent) = current.parent() {
            // If this component does not exist, the parent must still exist
            // (or remain inside root); canonicalize the parent as a second check.
            if parent.exists() {
                let canonical_parent = parent.canonicalize().ok()?;
                if !canonical_parent.starts_with(&root) {
                    return None;
                }
            }
        }
    }

    // Final containment check using the deepest existing ancestor.
    let mut ancestor = current.as_path();
    while !ancestor.exists() {
        ancestor = ancestor.parent()?;
    }
    let canonical_ancestor = ancestor.canonicalize().ok()?;
    if !canonical_ancestor.starts_with(&root) {
        return None;
    }
    if current == root {
        return None;
    }
    Some(current)
}

/// Validate a single filename (no path components).
pub fn validate_filename(filename: &str) -> bool {
    if filename.is_empty() || filename.len() > 255 {
        return false;
    }
    if filename == "." || filename == ".." || filename.contains("..") {
        return false;
    }
    if filename.starts_with('/')
        || filename.starts_with('\\')
        || filename.contains('/')
        || filename.contains('\\')
        || filename.contains('\0')
    {
        return false;
    }
    if filename.chars().any(|c| c.is_control()) {
        return false;
    }
    let bytes = filename.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return false;
    }
    true
}

// ---------------------------------------------------------------------
// Progress and pairing sessions
// ---------------------------------------------------------------------

/// Progress state for a file upload transfer.
#[derive(Clone, Debug, Default)]
pub struct TransferProgress {
    pub done: u64,
    pub total: u64,
    pub done_flag: bool,
    pub cancelled: bool,
}

impl TransferProgress {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update(&mut self, done: u64, total: u64, cancelled: bool) {
        self.done = done;
        self.total = total;
        self.done_flag = total > 0 && done >= total && !cancelled;
        self.cancelled = cancelled;
    }

    pub fn percentage(&self) -> u8 {
        if self.total == 0 {
            return 0;
        }
        ((self.done.min(self.total) as f64 / self.total as f64) * 100.0).floor() as u8
    }
}

/// A recorded pairing session between a sender and receiver.
#[derive(Clone, Debug)]
pub struct PairingSession {
    pub token: TransferToken,
    pub receiver_addr: String,
    pub sender_addr: Option<String>,
    pub progress: TransferProgress,
    created_at: u64,
    pub completed: bool,
}

impl PairingSession {
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self {
            token: TransferToken::new()?,
            receiver_addr: String::new(),
            sender_addr: None,
            progress: TransferProgress::new(),
            created_at: now_micros()?,
            completed: false,
        })
    }

    pub fn new_with_token(token: TransferToken, receiver_addr: String) -> anyhow::Result<Self> {
        Ok(Self {
            token,
            receiver_addr,
            sender_addr: None,
            progress: TransferProgress::new(),
            created_at: now_micros()?,
            completed: false,
        })
    }

    pub fn token_str(&self) -> String {
        self.token.as_str().to_string()
    }

    pub fn set_receiver_addr(&mut self, addr: String) {
        self.receiver_addr = addr;
    }

    pub fn set_sender_addr(&mut self, addr: String) {
        self.sender_addr = Some(addr);
    }

    pub fn update_progress(&mut self, progress: TransferProgress) {
        self.progress = progress;
    }

    pub fn complete(&mut self) {
        self.completed = true;
    }

    pub fn is_completed(&self) -> bool {
        self.completed
    }

    pub fn is_used(&self) -> bool {
        self.token.is_used() || self.token.is_in_flight() || self.progress.cancelled
    }

    /// Mark the session token used (kept for compatibility with early API).
    pub fn mark_used(&mut self) {
        self.token.mark_used();
        self.completed = true;
    }

    pub(crate) fn created_at(&self) -> u64 {
        self.created_at
    }
}

// ---------------------------------------------------------------------
// QR payload
// ---------------------------------------------------------------------

/// `rustyfiles-transfer://token@host:port` pairing payload.
#[derive(Clone, Debug, Default)]
pub struct QrPayload {
    payload: String,
}

impl QrPayload {
    pub fn new(token: &str, host: &str, port: u16) -> Self {
        Self {
            payload: format!("rustyfiles-transfer://{token}@{host}:{port}"),
        }
    }

    pub fn from_token(token: &TransferToken, host: &str, port: u16) -> Self {
        Self::new(token.as_str(), host, port)
    }

    pub fn as_str(&self) -> &str {
        &self.payload
    }

    pub fn parse(payload: &str) -> Option<(String, String, u16)> {
        let rest = payload.strip_prefix("rustyfiles-transfer://")?;
        let (token, host_port) = rest.split_once('@')?;
        if token.is_empty() || token.contains('/') || token.contains('@') {
            return None;
        }
        // Allow bracketed IPv6 or host:port.
        let (host, port) = if let Some(stripped) = host_port.strip_prefix('[') {
            let (h, rest) = stripped.split_once("]:")?;
            (format!("[{h}]"), rest.parse::<u16>().ok()?)
        } else {
            let (h, p) = host_port.rsplit_once(':')?;
            if h.is_empty() {
                return None;
            }
            (h.to_string(), p.parse::<u16>().ok()?)
        };
        Some((token.to_string(), host, port))
    }
}

// ---------------------------------------------------------------------
// HTTP response serializer
// ---------------------------------------------------------------------

fn reason_phrase(code: u16) -> &'static str {
    match code {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        410 => "Gone",
        411 => "Length Required",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        503 => "Service Unavailable",
        _ => "Error",
    }
}

fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

#[derive(Debug)]
struct HttpResponse {
    status: u16,
    content_type: &'static str,
    body: String,
}

impl HttpResponse {
    fn html(status: u16, body: String) -> Self {
        Self {
            status,
            content_type: "text/html; charset=utf-8",
            body,
        }
    }

    fn json(status: u16, body: String) -> Self {
        Self {
            status,
            content_type: "application/json; charset=utf-8",
            body,
        }
    }

    fn error(status: u16, message: impl AsRef<str>) -> Self {
        let msg = escape_html(message.as_ref());
        Self::html(
            status,
            format!(
                "<!doctype html><html><head><meta charset=\"utf-8\"><title>{status} {}</title></head>\
                 <body><h1>{status} {}</h1><p>{msg}</p></body></html>",
                reason_phrase(status),
                reason_phrase(status)
            ),
        )
    }

    fn as_bytes(&self) -> Vec<u8> {
        let body = self.body.as_bytes();
        let head = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\r\n",
            self.status,
            reason_phrase(self.status),
            self.content_type,
            body.len()
        );
        let mut out = Vec::with_capacity(head.len() + body.len());
        out.extend_from_slice(head.as_bytes());
        out.extend_from_slice(body);
        out
    }

    fn write_to(&self, stream: &mut TcpStream) -> io::Result<()> {
        stream.write_all(&self.as_bytes())?;
        stream.flush()
    }
}

impl fmt::Display for HttpResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            self.status,
            reason_phrase(self.status),
            self.content_type,
            self.body.len(),
            self.body
        )
    }
}

// ---------------------------------------------------------------------
// HTTP request parsing
// ---------------------------------------------------------------------

#[derive(Debug)]
struct RequestHead {
    method: String,
    target: String,
    version: String,
    headers: Vec<(String, String)>,
    peer: SocketAddr,
}

impl RequestHead {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn query_param(&self, name: &str) -> Option<String> {
        let (_, query) = self.target.split_once('?')?;
        for pair in query.split('&') {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            let k = percent_decode(k)?;
            if k == name {
                return percent_decode(v);
            }
        }
        None
    }

    fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or("")
    }
}

fn read_line_bounded(
    reader: &mut BufReader<TcpStream>,
    max: usize,
) -> Result<Option<Vec<u8>>, HttpResponse> {
    let mut line = Vec::with_capacity(64);
    loop {
        let mut byte = [0u8; 1];
        match reader.read(&mut byte) {
            Ok(0) => {
                if line.is_empty() {
                    return Ok(None);
                }
                return Err(HttpResponse::error(400, "Truncated request"));
            }
            Ok(_) => {
                line.push(byte[0]);
                if line.len() > max {
                    return Err(HttpResponse::error(431, "Request header too large"));
                }
                if byte[0] == b'\n' {
                    if line.ends_with(b"\r\n") {
                        line.truncate(line.len() - 2);
                    } else {
                        line.pop();
                    }
                    return Ok(Some(line));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == io::ErrorKind::TimedOut || e.kind() == io::ErrorKind::WouldBlock => {
                return Err(HttpResponse::error(408, "Request timeout"));
            }
            Err(_) => return Err(HttpResponse::error(400, "Malformed request")),
        }
    }
}

fn read_request_head(
    reader: &mut BufReader<TcpStream>,
    peer: SocketAddr,
) -> Result<Option<RequestHead>, HttpResponse> {
    let Some(first) = read_line_bounded(reader, MAX_HEADER_LINE)? else {
        return Ok(None);
    };
    let line = String::from_utf8(first)
        .map_err(|_| HttpResponse::error(400, "Request line is not valid UTF-8"))?;
    let mut parts = line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| HttpResponse::error(400, "Missing method"))?
        .to_string();
    let target = parts
        .next()
        .ok_or_else(|| HttpResponse::error(400, "Missing target"))?
        .to_string();
    let version = parts
        .next()
        .ok_or_else(|| HttpResponse::error(400, "Missing HTTP version"))?
        .to_string();
    if parts.next().is_some() {
        return Err(HttpResponse::error(400, "Malformed request line"));
    }
    if !method.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(HttpResponse::error(400, "Invalid method"));
    }
    if !(version == "HTTP/1.1" || version == "HTTP/1.0") {
        return Err(HttpResponse::error(400, "Unsupported HTTP version"));
    }
    if target.len() > 2048 || !target.starts_with('/') {
        return Err(HttpResponse::error(400, "Invalid request target"));
    }

    let mut headers: Vec<(String, String)> = Vec::new();
    let mut header_bytes = first.len() + 2;
    for _ in 0..MAX_HEADER_LINES {
        let raw = read_line_bounded(reader, MAX_HEADER_LINE)?
            .ok_or_else(|| HttpResponse::error(400, "Truncated headers"))?;
        header_bytes += raw.len() + 2;
        if header_bytes > MAX_HEADER_BYTES {
            return Err(HttpResponse::error(431, "Request headers too large"));
        }
        if raw.is_empty() {
            return Ok(Some(RequestHead {
                method,
                target,
                version,
                headers,
                peer,
            }));
        }
        let text = String::from_utf8(raw)
            .map_err(|_| HttpResponse::error(400, "Header is not valid UTF-8"))?;
        if text.starts_with(' ') || text.starts_with('\t') {
            return Err(HttpResponse::error(400, "Folded headers are not supported"));
        }
        let (name, value) = text
            .split_once(':')
            .ok_or_else(|| HttpResponse::error(400, "Malformed header"))?;
        let name = name.trim();
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
        {
            return Err(HttpResponse::error(400, "Invalid header name"));
        }
        let value = value.trim().to_string();
        if value.len() > 4096 {
            return Err(HttpResponse::error(431, "Header value too large"));
        }
        if headers.iter().any(|(k, _)| k.eq_ignore_ascii_case(name)) {
            // Reject duplicate Content-Length or Content-Type to prevent smuggling.
            if name.eq_ignore_ascii_case("content-length")
                || name.eq_ignore_ascii_case("content-type")
                || name.eq_ignore_ascii_case("transfer-encoding")
            {
                return Err(HttpResponse::error(400, "Duplicate request header"));
            }
        }
        headers.push((name.to_ascii_lowercase(), value));
    }
    Err(HttpResponse::error(431, "Too many request headers"))
}

fn parse_content_length(head: &RequestHead) -> Result<u64, HttpResponse> {
    if head.header("transfer-encoding").is_some() {
        return Err(HttpResponse::error(
            501,
            "Transfer-Encoding is not supported; send Content-Length",
        ));
    }
    let raw = head
        .header("content-length")
        .ok_or_else(|| HttpResponse::error(411, "Content-Length required"))?;
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(HttpResponse::error(400, "Invalid Content-Length"));
    }
    raw.parse::<u64>()
        .map_err(|_| HttpResponse::error(400, "Invalid Content-Length"))
}

// ---------------------------------------------------------------------
// Multipart streaming parser
// ---------------------------------------------------------------------

#[derive(Debug)]
enum UploadError {
    BadRequest(String),
    TooLarge(String),
    Cancelled,
    Io(io::Error),
}

impl UploadError {
    fn status(&self) -> u16 {
        match self {
            Self::BadRequest(_) => 400,
            Self::TooLarge(_) => 413,
            Self::Cancelled => 410,
            Self::Io(_) => 500,
        }
    }

    fn message(&self) -> String {
        match self {
            Self::BadRequest(m) | Self::TooLarge(m) => m.clone(),
            Self::Cancelled => "Transfer was cancelled".to_string(),
            Self::Io(e) => format!("Upload I/O error: {e}"),
        }
    }
}

impl From<io::Error> for UploadError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

struct BodyReader<'a> {
    inner: &'a mut dyn Read,
    remaining: u64,
    buf: Vec<u8>,
    pos: usize,
    consumed: u64,
    eof: bool,
}

impl<'a> BodyReader<'a> {
    fn new(inner: &'a mut dyn Read, content_length: u64) -> Self {
        Self {
            inner,
            remaining: content_length,
            buf: Vec::with_capacity(BODY_CHUNK),
            pos: 0,
            consumed: 0,
            eof: content_length == 0,
        }
    }

    fn available(&self) -> &[u8] {
        &self.buf[self.pos..]
    }

    fn advance(&mut self, n: usize) {
        self.pos += n;
        self.consumed = self.consumed.saturating_add(n as u64);
        if self.pos >= 32 * 1024 {
            self.buf.drain(..self.pos);
            self.pos = 0;
        }
    }

    fn fill_more(&mut self) -> Result<bool, UploadError> {
        if self.eof || self.remaining == 0 {
            self.eof = true;
            return Ok(false);
        }
        let want = usize::try_from(self.remaining.min(BODY_CHUNK as u64)).unwrap_or(BODY_CHUNK);
        let mut tmp = [0u8; BODY_CHUNK];
        loop {
            match self.inner.read(&mut tmp[..want]) {
                Ok(0) => {
                    self.eof = true;
                    return Ok(false);
                }
                Ok(n) => {
                    self.remaining = self.remaining.saturating_sub(n as u64);
                    self.buf.extend_from_slice(&tmp[..n]);
                    if self.remaining == 0 {
                        self.eof = true;
                    }
                    return Ok(true);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(UploadError::Io(e)),
            }
        }
    }

    fn ensure_available(&mut self, n: usize) -> Result<(), UploadError> {
        while self.available().len() < n && !self.eof {
            if !self.fill_more()? {
                break;
            }
        }
        Ok(())
    }

    fn read_crlf_line(&mut self, max: usize) -> Result<Vec<u8>, UploadError> {
        loop {
            if let Some(idx) = self.available().iter().position(|&b| b == b'\n') {
                let mut line = self.available()[..idx].to_vec();
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                self.advance(idx + 1);
                if line.len() > max {
                    return Err(UploadError::BadRequest("Multipart header too long".into()));
                }
                return Ok(line);
            }
            if self.available().len() > max + 2 {
                return Err(UploadError::BadRequest("Multipart header too long".into()));
            }
            if self.eof {
                return Err(UploadError::BadRequest("Truncated multipart body".into()));
            }
            self.fill_more()?;
        }
    }

    fn ensure_exhausted_whitespace(&mut self) -> Result<(), UploadError> {
        while self.fill_more()? {}
        if let Some(bad) = self
            .available()
            .iter()
            .find(|&&b| !matches!(b, b'\r' | b'\n' | b' ' | b'\t'))
        {
            let _ = bad;
            return Err(UploadError::BadRequest(
                "Unexpected data after final multipart boundary".into(),
            ));
        }
        let len = self.available().len();
        self.advance(len);
        Ok(())
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PartEnd {
    Next,
    Final,
}

fn check_cancelled(session: &Arc<Mutex<PairingSession>>) -> Result<(), UploadError> {
    let guard = session
        .lock()
        .map_err(|_| UploadError::Io(io::Error::other("session lock poisoned")))?;
    if guard.token.is_in_flight() || guard.progress.cancelled {
        Err(UploadError::Cancelled)
    } else {
        Ok(())
    }
}

fn update_progress(
    session: &Arc<Mutex<PairingSession>>,
    body: &BodyReader<'_>,
    content_length: u64,
) -> Result<(), UploadError> {
    let mut guard = session
        .lock()
        .map_err(|_| UploadError::Io(io::Error::other("session lock poisoned")))?;
    if guard.token.is_in_flight() || guard.progress.cancelled {
        return Err(UploadError::Cancelled);
    }
    guard
        .progress
        .update(body.consumed.min(content_length), content_length, false);
    Ok(())
}

struct TempGuard {
    path: PathBuf,
    armed: bool,
}

impl TempGuard {
    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn create_temp_file(root: &Path) -> Result<(PathBuf, File), UploadError> {
    for _ in 0..8 {
        let suffix = random_hex(12).map_err(|e| UploadError::Io(io::Error::other(e.to_string())))?;
        let path = root.join(format!(".rfa-upload-{suffix}.tmp"));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(UploadError::Io(e)),
        }
    }
    Err(UploadError::Io(io::Error::other(
        "could not allocate a unique temp file",
    )))
}

fn commit_temp_no_overwrite(temp: &Path, target: &Path) -> io::Result<()> {
    match fs::hard_link(temp, target) {
        Ok(()) => {
            let _ = fs::remove_file(temp);
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(e),
        Err(e)
            if e.kind() == io::ErrorKind::Unsupported
                || e.kind() == io::ErrorKind::PermissionDenied =>
        {
            // Filesystems without hard links (FUSE/FAT): fall back to a checked rename.
            if fs::symlink_metadata(target).is_ok() {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "destination exists",
                ));
            }
            fs::rename(temp, target)
        }
        Err(e) => Err(e),
    }
}

fn split_name(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(idx) if idx > 0 && idx + 1 < name.len() => (&name[..idx], &name[idx..]),
        _ => (name, ""),
    }
}

fn unique_destination_path(root: &Path, filename: &str) -> Result<PathBuf, UploadError> {
    let direct = root.join(filename);
    if fs::symlink_metadata(&direct).is_err() {
        return Ok(direct);
    }
    let (stem, ext) = split_name(filename);
    for n in 2..=10_000u32 {
        let candidate = if ext.is_empty() {
            format!("{stem} ({n})")
        } else {
            format!("{stem} ({n}){ext}")
        };
        if !validate_filename(&candidate) {
            return Err(UploadError::BadRequest("Invalid filename".into()));
        }
        let path = root.join(&candidate);
        if fs::symlink_metadata(&path).is_err() {
            return Ok(path);
        }
    }
    Err(UploadError::BadRequest(
        "Too many duplicate filenames".into(),
    ))
}

fn split_header_semicolons(value: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut escaped = false;
    for ch in value.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_quotes => escaped = true,
            '"' => {
                in_quotes = !in_quotes;
                current.push(ch);
            }
            ';' if !in_quotes => {
                parts.push(std::mem::take(&mut current));
            }
            _ => current.push(ch),
        }
    }
    parts.push(current);
    parts
}

fn unquote_param(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        let inner = &trimmed[1..trimmed.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            } else {
                out.push(ch);
            }
        }
        out
    } else {
        trimmed.to_string()
    }
}

/// Parse `Content-Disposition` and return `(disposition, name, filename)`.
fn parse_content_disposition(value: &str) -> (String, Option<String>, Option<String>) {
    let parts = split_header_semicolons(value);
    let disposition = parts
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let mut name = None;
    let mut filename = None;
    let mut filename_extended = None;
    for part in parts.iter().skip(1) {
        let Some((key, raw)) = part.split_once('=') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let val = unquote_param(raw);
        match key.as_str() {
            "name" => name = Some(val),
            "filename" => filename = Some(val),
            "filename*" => {
                // RFC 5987: charset'lang'percent-encoded-value
                let encoded = val
                    .splitn(3, '\'')
                    .nth(2)
                    .unwrap_or(val.as_str());
                if let Some(decoded) = percent_decode(encoded) {
                    filename_extended = Some(decoded);
                }
            }
            _ => {}
        }
    }
    (
        disposition,
        name,
        filename_extended.or(filename),
    )
}

/// Parse the boundary parameter from `multipart/form-data; boundary=...`.
fn parse_boundary(content_type: &str) -> Result<String, UploadError> {
    let parts = split_header_semicolons(content_type);
    let media = parts
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    if media != "multipart/form-data" {
        return Err(UploadError::BadRequest(
            "Expected multipart/form-data upload".into(),
        ));
    }
    for part in parts.iter().skip(1) {
        if let Some((key, raw)) = part.split_once('=') {
            if key.trim().eq_ignore_ascii_case("boundary") {
                let boundary = unquote_param(raw);
                if boundary.is_empty()
                    || boundary.len() > MAX_BOUNDARY_LEN
                    || boundary.chars().any(|c| c.is_control() || c == ' ')
                {
                    return Err(UploadError::BadRequest("Invalid multipart boundary".into()));
                }
                return Ok(boundary);
            }
        }
    }
    Err(UploadError::BadRequest(
        "Missing multipart boundary parameter".into(),
    ))
}

fn write_part_chunk(
    writer: Option<&mut File>,
    data: &[u8],
    part_bytes: &mut u64,
    total_bytes: &mut u64,
    max_file: u64,
    max_total: u64,
) -> Result<(), UploadError> {
    if data.is_empty() {
        return Ok(());
    }
    if let Some(file) = writer {
        *part_bytes = part_bytes.saturating_add(data.len() as u64);
        if max_file > 0 && *part_bytes > max_file {
            return Err(UploadError::TooLarge(format!(
                "File exceeds per-file limit of {max_file} bytes"
            )));
        }
        *total_bytes = total_bytes.saturating_add(data.len() as u64);
        if max_total > 0 && *total_bytes > max_total {
            return Err(UploadError::TooLarge(format!(
                "Transfer exceeds total limit of {max_total} bytes"
            )));
        }
        file.write_all(data)?;
    }
    Ok(())
}

/// Stream bytes until the next `\r\n--boundary` delimiter, writing file parts to
/// `writer` and skipping non-file parts. Returns the delimiter suffix and the
/// number of bytes written to the file (0 for skipped parts).
#[allow(clippy::too_many_arguments)]
fn copy_part_until_boundary(
    body: &mut BodyReader<'_>,
    boundary: &str,
    mut writer: Option<&mut File>,
    session: &Arc<Mutex<PairingSession>>,
    content_length: u64,
    max_file: u64,
    max_total: u64,
    total_written: &mut u64,
) -> Result<(PartEnd, u64), UploadError> {
    let delimiter = format!("\r\n--{boundary}");
    let delim = delimiter.as_bytes();
    let mut part_bytes = 0u64;

    loop {
        check_cancelled(session)?;
        // Need enough lookahead to confirm the delimiter and its 2-byte suffix.
        let need = delim.len() + 2;
        body.ensure_available(need)?;
        let avail = body.available();
        if let Some(idx) = find_subslice(avail, delim) {
            if avail.len() < idx + need {
                if body.eof {
                    return Err(UploadError::BadRequest("Truncated multipart boundary".into()));
                }
                body.fill_more()?;
                continue;
            }
            let suffix = &avail[idx + delim.len()..idx + delim.len() + 2];
            if suffix == b"\r\n" || suffix == b"--" {
                let is_final = suffix == b"--";
                let data = avail[..idx].to_vec();
                write_part_chunk(
                    writer.as_deref_mut(),
                    &data,
                    &mut part_bytes,
                    total_written,
                    max_file,
                    max_total,
                )?;
                body.advance(idx + delim.len() + 2);
                update_progress(session, body, content_length)?;
                let end = if is_final {
                    PartEnd::Final
                } else {
                    PartEnd::Next
                };
                return Ok((end, part_bytes));
            }
            // False delimiter occurrence inside data: emit one byte and keep scanning.
            let one = avail[..idx + 1].to_vec();
            write_part_chunk(
                writer.as_deref_mut(),
                &one,
                &mut part_bytes,
                total_written,
                max_file,
                max_total,
            )?;
            body.advance(idx + 1);
            update_progress(session, body, content_length)?;
            continue;
        }
        if body.eof {
            return Err(UploadError::BadRequest("Truncated multipart body".into()));
        }
        let avail_len = body.available().len();
        if avail_len > delim.len() + 1 {
            let keep = delim.len() + 1;
            let data = body.available()[..avail_len - keep].to_vec();
            write_part_chunk(
                writer.as_deref_mut(),
                &data,
                &mut part_bytes,
                total_written,
                max_file,
                max_total,
            )?;
            body.advance(avail_len - keep);
            update_progress(session, body, content_length)?;
        } else {
            body.fill_more()?;
        }
    }
}

struct CommittedFile {
    name: String,
    bytes: u64,
}

fn read_part_headers(body: &mut BodyReader<'_>) -> Result<Vec<(String, String)>, UploadError> {
    let mut headers = Vec::new();
    let mut total = 0usize;
    for _ in 0..32 {
        let line = body.read_crlf_line(MAX_HEADER_LINE)?;
        total += line.len() + 2;
        if total > MAX_HEADER_BYTES / 4 {
            return Err(UploadError::BadRequest("Multipart headers too large".into()));
        }
        if line.is_empty() {
            return Ok(headers);
        }
        let text = String::from_utf8(line)
            .map_err(|_| UploadError::BadRequest("Multipart header is not UTF-8".into()))?;
        let (name, value) = text
            .split_once(':')
            .ok_or_else(|| UploadError::BadRequest("Malformed multipart header".into()))?;
        headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
    }
    Err(UploadError::BadRequest("Too many multipart headers".into()))
}

fn part_header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

#[allow(clippy::too_many_arguments)]
fn process_multipart(
    reader: &mut dyn Read,
    content_length: u64,
    boundary: &str,
    dest_root: &Path,
    max_total: u64,
    max_file: u64,
    session: &Arc<Mutex<PairingSession>>,
) -> Result<Vec<CommittedFile>, UploadError> {
    if boundary.is_empty()
        || boundary.len() > MAX_BOUNDARY_LEN
        || boundary.chars().any(|c| c.is_control() || c == ' ')
    {
        return Err(UploadError::BadRequest("Invalid multipart boundary".into()));
    }
    let root = dest_root.canonicalize().map_err(UploadError::Io)?;
    if !root.is_dir() {
        return Err(UploadError::BadRequest(
            "Destination root is not a directory".into(),
        ));
    }

    let mut body = BodyReader::new(reader, content_length);
    let first = body.read_crlf_line(MAX_HEADER_LINE)?;
    let expected_open = format!("--{boundary}");
    let expected_close = format!("--{boundary}--");
    if first.as_slice() == expected_close.as_bytes() {
        body.ensure_exhausted_whitespace()?;
        return Err(UploadError::BadRequest("No files in upload".into()));
    }
    if first.as_slice() != expected_open.as_bytes() {
        return Err(UploadError::BadRequest(
            "Malformed multipart opening boundary".into(),
        ));
    }

    let mut committed: Vec<CommittedFile> = Vec::new();
    let mut created_paths: Vec<PathBuf> = Vec::new();
    let mut total_written = 0u64;

    let result = (|| -> Result<Vec<CommittedFile>, UploadError> {
        loop {
            check_cancelled(session)?;
            let headers = read_part_headers(&mut body)?;
            let disposition = part_header(&headers, "content-disposition")
                .ok_or_else(|| UploadError::BadRequest("Missing Content-Disposition".into()))?;
            let (disp, _name, filename) = parse_content_disposition(disposition);
            if disp != "form-data" {
                return Err(UploadError::BadRequest(
                    "Content-Disposition must be form-data".into(),
                ));
            }

            if let Some(filename) = filename {
                if filename.is_empty() || !validate_filename(&filename) {
                    return Err(UploadError::BadRequest(
                        "Invalid or unsafe filename".into(),
                    ));
                }
                // Defence in depth: sanitize_path also verifies no path escape/symlink.
                let sanitized = sanitize_path(&root, &filename)
                    .ok_or_else(|| UploadError::BadRequest("Unsafe upload path".into()))?;
                let target = unique_destination_path(&root, &filename)?;
                if sanitized.parent() != Some(root.as_path()) {
                    return Err(UploadError::BadRequest("Unsafe upload path".into()));
                }
                let (temp_path, mut temp_file) = create_temp_file(&root)?;
                let mut guard = TempGuard {
                    path: temp_path.clone(),
                    armed: true,
                };
                let (end, bytes) = copy_part_until_boundary(
                    &mut body,
                    boundary,
                    Some(&mut temp_file),
                    session,
                    content_length,
                    max_file,
                    max_total,
                    &mut total_written,
                )?;
                temp_file.flush()?;
                temp_file.sync_all()?;
                drop(temp_file);
                // Re-resolve at commit time to avoid symlink swaps.
                let check = sanitize_path(&root, &filename)
                    .ok_or_else(|| UploadError::BadRequest("Unsafe upload path".into()))?;
                if check.parent() != Some(root.as_path()) {
                    return Err(UploadError::BadRequest("Unsafe upload path".into()));
                }
                commit_temp_no_overwrite(&temp_path, &target).map_err(UploadError::Io)?;
                guard.disarm();
                created_paths.push(target);
                committed.push(CommittedFile {
                    name: filename,
                    bytes,
                });
                if end == PartEnd::Final {
                    body.ensure_exhausted_whitespace()?;
                    break;
                }
            } else {
                // Non-file form field: consume/skip it bounded by body limits.
                let (end, _) = copy_part_until_boundary(
                    &mut body,
                    boundary,
                    None,
                    session,
                    content_length,
                    max_file,
                    max_total,
                    &mut total_written,
                )?;
                if end == PartEnd::Final {
                    body.ensure_exhausted_whitespace()?;
                    break;
                }
            }
        }
        if committed.is_empty() {
            return Err(UploadError::BadRequest("No files in upload".into()));
        }
        Ok(committed)
    })();

    if result.is_err() {
        // All-or-nothing cleanup: remove only files created by this request.
        for path in created_paths {
            let _ = fs::remove_file(path);
        }
    }
    result
}

// ---------------------------------------------------------------------
// HTTP receiver
// ---------------------------------------------------------------------

struct ActiveGuard(Arc<AtomicUsize>);

impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Local Wi-Fi transfer HTTP receiver.
pub struct HttpReceiver {
    listener: Arc<Mutex<Option<TcpListener>>>,
    session: Arc<Mutex<PairingSession>>,
    port: u16,
    dest_dir: PathBuf,
    max_size: u64,
    max_file_size: u64,
    active_connections: Arc<AtomicUsize>,
    running: Arc<AtomicBool>,
    lan_mode: bool,
    loopback: bool,
    bind_addr: String,
}

impl HttpReceiver {
    /// Create a loopback-only receiver on `port` (0 picks an ephemeral port).
    pub fn new(port: u16, dest_dir: PathBuf, max_size: u64) -> anyhow::Result<Self> {
        Self::new_with_bind("127.0.0.1", port, dest_dir, max_size)
    }

    /// Create a LAN-exposed receiver (`0.0.0.0`) with explicit exposure.
    pub fn new_lan(port: u16, dest_dir: PathBuf, max_size: u64) -> anyhow::Result<Self> {
        Self::new_with_bind("0.0.0.0", port, dest_dir, max_size)
    }

    /// Create a receiver bound to a specific IPv4 address.
    pub fn new_with_bind(
        bind_addr: &str,
        port: u16,
        dest_dir: PathBuf,
        max_size: u64,
    ) -> anyhow::Result<Self> {
        fs::create_dir_all(&dest_dir).context("cannot create destination directory")?;
        let canonical = dest_dir
            .canonicalize()
            .context("cannot resolve destination directory")?;
        if !canonical.is_dir() {
            anyhow::bail!("destination path is not a directory");
        }
        let listener = TcpListener::bind((bind_addr, port)).context("cannot bind receiver")?;
        let actual_port = listener.local_addr()?.port();
        let lan_mode = bind_addr == "0.0.0.0";
        let loopback = bind_addr == "127.0.0.1" || bind_addr == "localhost" || bind_addr == "::1";
        let session = PairingSession::new()?;
        let mut this = Self {
            listener: Arc::new(Mutex::new(Some(listener))),
            session: Arc::new(Mutex::new(session)),
            port: actual_port,
            dest_dir: canonical,
            max_size,
            max_file_size: max_size,
            active_connections: Arc::new(AtomicUsize::new(0)),
            running: Arc::new(AtomicBool::new(true)),
            lan_mode,
            loopback,
            bind_addr: bind_addr.to_string(),
        };
        let advertised = this.receiver_addr();
        if let Ok(mut guard) = this.session.lock() {
            guard.set_receiver_addr(advertised);
        }
        Ok(this)
    }

    /// Override the per-file upload limit (`0` = unlimited).
    pub fn with_max_file_size(mut self, max_file_size: u64) -> Self {
        self.max_file_size = max_file_size;
        self
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn dest_dir(&self) -> &Path {
        &self.dest_dir
    }

    /// The active token string (for displaying/QR on the receiver device).
    pub fn token_string(&self) -> anyhow::Result<String> {
        let guard = self
            .session
            .lock()
            .map_err(|_| anyhow!("session lock poisoned"))?;
        Ok(guard.token.as_str().to_string())
    }

    /// Address to advertise to senders. For LAN mode this is the reachable LAN
    /// IP (never `127.0.0.1`); if no LAN interface is available this returns a
    /// clear unavailable marker instead of a loopback address.
    pub fn receiver_addr(&self) -> String {
        if self.lan_mode {
            match Self::local_lan_ip() {
                Some(ip) => format!("{ip}:{}", self.port),
                None => format!("LAN unavailable (bound 0.0.0.0:{})", self.port),
            }
        } else if self.loopback {
            format!("127.0.0.1:{}", self.port)
        } else {
            format!("{}:{}", self.bind_addr, self.port)
        }
    }

    pub fn is_lan_exposed(&self) -> bool {
        self.lan_mode
    }

    /// Best-effort local LAN IPv4 address using a UDP routing lookup (no
    /// packets are sent).
    pub fn local_lan_ip() -> Option<String> {
        let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
        if socket.connect("8.8.8.8:80").is_err() {
            return None;
        }
        let addr = socket.local_addr().ok()?;
        let ip = addr.ip();
        if ip.is_loopback() || ip.is_unspecified() {
            return None;
        }
        Some(ip.to_string())
    }

    /// Run the accept loop. Blocks until [`Self::stop`] is called.
    pub fn run(&self) -> anyhow::Result<()> {
        let listener = {
            let guard = self
                .listener
                .lock()
                .map_err(|_| anyhow!("listener lock poisoned"))?;
            match guard.as_ref() {
                Some(l) => l.try_clone().context("cannot clone listener")?,
                None => return Ok(()),
            }
        };
        listener.set_nonblocking(true)?;
        let bind_info = if self.lan_mode {
            format!("LAN http://{}", self.receiver_addr())
        } else {
            format!("http://{}", self.receiver_addr())
        };
        println!("HTTP receiver started on {bind_info}");

        while self.running.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, peer)) => {
                    let active = self.active_connections.fetch_add(1, Ordering::SeqCst);
                    if active >= MAX_CONNECTIONS {
                        self.active_connections.fetch_sub(1, Ordering::SeqCst);
                        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                        let mut s = stream;
                        let _ = HttpResponse::error(503, "Too many concurrent connections")
                            .write_to(&mut s);
                        continue;
                    }
                    let guard = ActiveGuard(Arc::clone(&self.active_connections));
                    let session = Arc::clone(&self.session);
                    let dest_dir = self.dest_dir.clone();
                    let max_size = self.max_size;
                    let max_file_size = self.max_file_size;
                    let running = Arc::clone(&self.running);
                    let spawn = std::thread::Builder::new()
                        .name("rfa-http-conn".to_string())
                        .spawn(move || {
                            let _guard = guard;
                            if let Err(e) = handle_connection(
                                stream,
                                peer,
                                &session,
                                &dest_dir,
                                max_size,
                                max_file_size,
                                &running,
                            ) {
                                log::debug!("HTTP connection error: {e:#}");
                            }
                        });
                    if let Err(e) = spawn {
                        log::debug!("HTTP worker spawn failed: {e}");
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    if !self.running.load(Ordering::SeqCst) {
                        break;
                    }
                    log::debug!("HTTP accept error: {e}");
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        }
        Ok(())
    }

    /// Stop the listener and request the accept loop to exit promptly.
    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
        if let Ok(mut guard) = self.listener.lock() {
            let _ = guard.take();
        }
    }
}

fn validate_token(
    session: &Arc<Mutex<PairingSession>>,
    supplied: &str,
) -> Result<(), HttpResponse> {
    let guard = session
        .lock()
        .map_err(|_| HttpResponse::error(500, "Session state unavailable"))?;
    if !ct_eq(supplied.as_bytes(), guard.token.as_str().as_bytes()) {
        return Err(HttpResponse::error(403, "Invalid token"));
    }
    let now = now_micros_lossy();
    if guard.token.is_expired(now) {
        return Err(HttpResponse::error(410, "Token has expired"));
    }
    if guard.token.is_used() {
        return Err(HttpResponse::error(410, "Token has already been used"));
    }
    if guard.token.is_in_flight() {
        return Err(HttpResponse::error(410, "Transfer was cancelled"));
    }
    Ok(())
}

fn token_page(
    token: &str,
    addr: &str,
    max_size: u64,
    peer_is_loopback: bool,
    supplied_token: Option<&str>,
) -> String {
    let max_label = if max_size == 0 {
        "unlimited".to_string()
    } else {
        format!("{} MB", max_size / 1_000_000)
    };
    let token_html = escape_html(token);
    let addr_html = escape_html(addr);
    let action_token = supplied_token
        .filter(|t| !t.is_empty())
        .map(|t| escape_html(t))
        .unwrap_or_else(|| if peer_is_loopback { token_html.clone() } else { String::new() });
    let token_display = if peer_is_loopback {
        format!("<p>One-time token: <code>{token_html}</code></p>")
    } else {
        "<p>Scan the QR code shown on the receiver device or enter the one-time token below.</p>\
         <form method=\"get\" action=\"/receive\"><label for=\"token\">Token:</label> \
         <input id=\"token\" name=\"token\" autocomplete=\"off\"/> \
         <input type=\"submit\" value=\"Continue\"/></form>"
            .to_string()
    };
    let upload_form = if action_token.is_empty() {
        String::new()
    } else {
        format!(
            "<form action=\"/upload?token={action_token}\" method=\"post\" enctype=\"multipart/form-data\">\
             <label for=\"files\">Select files to upload:</label><br/>\
             <input id=\"files\" type=\"file\" name=\"files\" multiple/><br/>\
             <input type=\"submit\" value=\"Upload files\"/></form>"
        )
    };
    let warning = if addr.starts_with("127.0.0.1") || addr.starts_with("localhost") {
        ""
    } else {
        "<p><strong>Warning:</strong> this receiver is exposed on the local network over plain HTTP. \
         Only use it on a trusted network and stop it after the transfer.</p>"
    };
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>RustyFiles Receive</title></head>\
         <body><h1>RustyFiles Wi-Fi Transfer</h1>{warning}\
         {token_display}<p>Receiver address: <code>{addr_html}</code></p>\
         <p>Maximum upload size: {max_label}</p>{upload_form}\
         <p><small>Token expires in 5 minutes. Each token can only be used once.</small></p></body></html>"
    )
}

fn handle_connection(
    stream: TcpStream,
    peer: SocketAddr,
    session: &Arc<Mutex<PairingSession>>,
    dest_dir: &Path,
    max_size: u64,
    max_file_size: u64,
    running: &AtomicBool,
) -> anyhow::Result<()> {
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    let mut writer = stream.try_clone()?;
    let mut reader = BufReader::new(stream);

    let response = match read_request_head(&mut reader, peer) {
        Ok(None) => return Ok(()),
        Ok(Some(head)) => route_request(
            &head,
            &mut reader,
            session,
            dest_dir,
            max_size,
            max_file_size,
            running,
        ),
        Err(resp) => resp,
    };
    response.write_to(&mut writer)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn route_request(
    head: &RequestHead,
    reader: &mut BufReader<TcpStream>,
    session: &Arc<Mutex<PairingSession>>,
    dest_dir: &Path,
    max_size: u64,
    max_file_size: u64,
    running: &AtomicBool,
) -> HttpResponse {
    let path = head.path();
    let supplied_token = head.query_param("token");
    let peer_is_loopback = head.peer.ip().is_loopback();

    if path == "/" || path.is_empty() {
        if head.method != "GET" {
            return HttpResponse::error(405, "Method not allowed");
        }
        return HttpResponse::html(
            200,
            "<!doctype html><html><body><h1>RustyFiles Transfer Receiver</h1>\
             <p>Open <code>/receive</code> to start a transfer.</p></body></html>"
                .to_string(),
        );
    }

    if path == "/receive" {
        if head.method != "GET" {
            return HttpResponse::error(405, "Method not allowed");
        }
        let guard = match session.lock() {
            Ok(g) => g,
            Err(_) => return HttpResponse::error(500, "Session state unavailable"),
        };
        let token = guard.token.as_str().to_string();
        let addr = guard.receiver_addr.clone();
        drop(guard);
        let page = token_page(
            &token,
            &addr,
            max_size,
            peer_is_loopback,
            supplied_token.as_deref(),
        );
        return HttpResponse::html(200, page);
    }

    let token = match supplied_token {
        Some(t) if !t.is_empty() => t,
        _ => return HttpResponse::error(400, "Missing token parameter"),
    };
    if let Err(resp) = validate_token(session, &token) {
        return resp;
    }

    match (head.method.as_str(), path) {
        ("GET", "/status") => {
            let guard = match session.lock() {
                Ok(g) => g,
                Err(_) => return HttpResponse::error(500, "Session state unavailable"),
            };
            let p = &guard.progress;
            let body = format!(
                "{{\"done\":{},\"total\":{},\"percentage\":{},\"completed\":{},\"cancelled\":{}}}",
                p.done,
                p.total,
                p.percentage(),
                guard.completed,
                p.cancelled || guard.token.is_in_flight()
            );
            HttpResponse::json(200, body)
        }
        ("GET", "/cancel") => {
            let mut guard = match session.lock() {
                Ok(g) => g,
                Err(_) => return HttpResponse::error(500, "Session state unavailable"),
            };
            guard.token.mark_in_flight();
            guard.progress.cancelled = true;
            drop(guard);
            HttpResponse::html(
                200,
                "<!doctype html><html><body><h1>Transfer Cancelled</h1>\
                 <p>The transfer has been cancelled.</p></body></html>"
                    .to_string(),
            )
        }
        ("POST", "/upload") => {
            let content_type = match head.header("content-type") {
                Some(v) => v,
                None => return HttpResponse::error(415, "Content-Type required"),
            };
            let boundary = match parse_boundary(content_type) {
                Ok(b) => b,
                Err(e) => return HttpResponse::error(e.status(), e.message()),
            };
            let content_length = match parse_content_length(head) {
                Ok(n) => n,
                Err(resp) => return resp,
            };
            if content_length == 0 {
                return HttpResponse::error(400, "Empty upload body");
            }
            if max_size > 0 && content_length > max_size {
                return HttpResponse::error(
                    413,
                    format!("Upload body exceeds limit of {max_size} bytes"),
                );
            }
            if !running.load(Ordering::SeqCst) {
                return HttpResponse::error(503, "Receiver is stopping");
            }

            // Reserve the session for this upload (prevents concurrent replay).
            {
                let mut guard = match session.lock() {
                    Ok(g) => g,
                    Err(_) => return HttpResponse::error(500, "Session state unavailable"),
                };
                if guard.token.is_used()
                    || guard.token.is_in_flight()
                    || guard.token.is_uploading()
                {
                    return HttpResponse::error(410, "Token is no longer usable");
                }
                guard.token.uploading = true;
                guard.progress.update(0, content_length, false);
                guard.set_sender_addr(head.peer.to_string());
            }

            let result = process_multipart(
                reader,
                content_length,
                &boundary,
                dest_dir,
                max_size,
                max_file_size,
                session,
            );

            match result {
                Ok(files) => {
                    let mut guard = match session.lock() {
                        Ok(g) => g,
                        Err(_) => return HttpResponse::error(500, "Session state unavailable"),
                    };
                    guard.token.mark_used();
                    guard.progress.update(content_length, content_length, false);
                    guard.complete();
                    drop(guard);

                    let mut list = String::new();
                    for f in &files {
                        list.push_str(&format!(
                            "<li><code>{}</code> ({} bytes)</li>",
                            escape_html(&f.name),
                            f.bytes
                        ));
                    }
                    HttpResponse::html(
                        200,
                        format!(
                            "<!doctype html><html><body><h1>Upload Successful</h1>\
                             <p>Committed {} file(s):</p><ul>{list}</ul>\
                             <p>Token has been consumed.</p></body></html>",
                            files.len()
                        ),
                    )
                }
                Err(err) => {
                    let cancelled = matches!(err, UploadError::Cancelled);
                    if let Ok(mut guard) = session.lock() {
                        if cancelled {
                            guard.token.mark_in_flight();
                            guard.progress.cancelled = true;
                        } else {
                            guard.token.uploading = false;
                        }
                    }
                    HttpResponse::error(err.status(), err.message())
                }
            }
        }
        (_, "/status") | (_, "/cancel") | (_, "/upload") => {
            HttpResponse::error(405, "Method not allowed")
        }
        _ => HttpResponse::error(404, "Not found"),
    }
}

// ---------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn test_session() -> Arc<Mutex<PairingSession>> {
        Arc::new(Mutex::new(PairingSession::new().unwrap()))
    }

    #[test]
    fn token_has_128_bits_and_expires() {
        let token = TransferToken::new().unwrap();
        assert_eq!(token.as_str().len(), 32);
        assert!(token.as_str().bytes().all(|b| b.is_ascii_hexdigit()));
        let now = now_micros().unwrap();
        assert!(!token.is_expired(now));
        assert!(token.is_expired(now.saturating_add(301_000_000)));
        let short = TransferToken::new_with_expiry(1).unwrap();
        assert!(short.is_expired(now.saturating_add(2_000_000)));
    }

    #[test]
    fn token_replay_and_cancel_state() {
        let mut token = TransferToken::new().unwrap();
        assert!(!token.is_used());
        token.mark_used();
        assert!(token.is_used());
        let mut cancelled = TransferToken::new().unwrap();
        cancelled.mark_in_flight();
        assert!(cancelled.is_in_flight());
    }

    #[test]
    fn sanitize_path_rejects_traversal_and_absolute() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert!(sanitize_path(root, "../outside.txt").is_none());
        assert!(sanitize_path(root, "folder/../../outside.txt").is_none());
        assert!(sanitize_path(root, "/etc/passwd").is_none());
        assert!(sanitize_path(root, "..").is_none());
        assert!(sanitize_path(root, ".").is_none());
        assert!(sanitize_path(root, "a//b").is_none());
        assert!(sanitize_path(root, "a\\b").is_none());
        assert!(sanitize_path(root, "C:\\evil").is_none());
        assert!(sanitize_path(root, "test..file").is_none());
        assert!(sanitize_path(root, "a/b.txt").is_some());
    }

    #[test]
    fn validate_filename_cases() {
        assert!(validate_filename("document.pdf"));
        assert!(validate_filename("résumé 2026.txt"));
        assert!(!validate_filename(""));
        assert!(!validate_filename("/etc/passwd"));
        assert!(!validate_filename(".."));
        assert!(!validate_filename("test..file"));
        assert!(!validate_filename("a/b"));
        assert!(!validate_filename("a\\b"));
        assert!(!validate_filename("bad\nname"));
    }

    #[cfg(unix)]
    #[test]
    fn sanitize_path_rejects_symlink_escape() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let link = dir.path().join("link");
        symlink(outside.path(), &link).unwrap();
        assert!(sanitize_path(dir.path(), "link/escape.txt").is_none());
    }

    #[test]
    fn qr_payload_roundtrip() {
        let token = TransferToken::new().unwrap();
        let payload = QrPayload::from_token(&token, "192.168.1.50", 5555);
        let parsed = QrPayload::parse(payload.as_str()).unwrap();
        assert_eq!(parsed.0, token.as_str());
        assert_eq!(parsed.1, "192.168.1.50");
        assert_eq!(parsed.2, 5555);
        assert!(QrPayload::parse("not-valid").is_none());
    }

    #[test]
    fn pairing_session_and_progress() {
        let mut session = PairingSession::new().unwrap();
        assert!(!session.is_completed());
        assert!(!session.is_used());
        session.update_progress(TransferProgress {
            done: 50,
            total: 100,
            done_flag: false,
            cancelled: false,
        });
        assert_eq!(session.progress.percentage(), 50);
        session.mark_used();
        assert!(session.is_used());
        assert!(session.is_completed());
    }

    #[test]
    fn response_serializer_has_headers_and_length() {
        let resp = HttpResponse::error(400, "bad <tag>");
        let text = String::from_utf8(resp.as_bytes()).unwrap();
        assert!(text.starts_with("HTTP/1.1 400 Bad Request\r\n"));
        assert!(text.contains("Content-Type: text/html; charset=utf-8\r\n"));
        assert!(text.contains("Connection: close\r\n"));
        let body = &resp.body;
        assert!(text.contains(&format!("Content-Length: {}\r\n", body.len())));
        assert!(text.contains("bad &lt;tag&gt;"));
    }

    #[test]
    fn multipart_parses_multiple_files_and_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let session = Arc::new(Mutex::new(PairingSession::new().unwrap()));
        let boundary = "BOUNDARY123";
        let body = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"a.txt\"\r\n\
             Content-Type: text/plain\r\n\r\nhello\r\n--{boundary}\r\n\
             Content-Disposition: form-data; name=\"files\"; filename=\"résumé.txt\"\r\n\r\nworld\r\n\
             --{boundary}--\r\n"
        );
        let len = body.len() as u64;
        let mut reader = body.as_bytes();
        let files = process_multipart(
            &mut reader,
            len,
            boundary,
            root,
            1024 * 1024,
            1024 * 1024,
            &session,
        )
        .unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(fs::read(root.join("a.txt")).unwrap(), b"hello");
        assert_eq!(fs::read(root.join("résumé.txt")).unwrap(), b"world");

        // Second upload with same filename must not overwrite the existing file.
        let body2 = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"a.txt\"\r\n\r\nnew\r\n--{boundary}--\r\n"
        );
        let len2 = body2.len() as u64;
        let mut reader2 = body2.as_bytes();
        let files2 = process_multipart(
            &mut reader2,
            len2,
            boundary,
            root,
            1024 * 1024,
            1024 * 1024,
            &session,
        )
        .unwrap();
        assert_eq!(files2.len(), 1);
        assert_eq!(files2[0].name, "a (2).txt");
        assert_eq!(fs::read(root.join("a.txt")).unwrap(), b"hello");
        assert_eq!(fs::read(root.join("a (2).txt")).unwrap(), b"new");
    }

    #[test]
    fn multipart_rejects_traversal_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let session = Arc::new(Mutex::new(PairingSession::new().unwrap()));
        let boundary = "B";
        let body = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"../outside.txt\"\r\n\r\nbad\r\n--{boundary}--\r\n"
        );
        let len = body.len() as u64;
        let mut reader = body.as_bytes();
        let err = process_multipart(
            &mut reader,
            len,
            boundary,
            dir.path(),
            1024,
            1024,
            &session,
        )
        .unwrap_err();
        assert!(matches!(err, UploadError::BadRequest(_)));
        assert!(!dir.path().parent().unwrap().join("outside.txt").exists());
        let entries: Vec<_> = fs::read_dir(dir.path()).unwrap().collect();
        assert!(entries.is_empty(), "no temp files left behind");
    }

    #[test]
    fn multipart_rejects_truncated_and_oversized_with_cleanup() {
        let dir = tempfile::tempdir().unwrap();
        let session = Arc::new(Mutex::new(PairingSession::new().unwrap()));
        let boundary = "B";
        let good = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"ok.txt\"\r\n\r\nhello world\r\n--{boundary}--\r\n"
        );
        // Truncated (no closing delimiter).
        let truncated = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"t.txt\"\r\n\r\nhello"
        );
        let mut r = truncated.as_bytes();
        let err = process_multipart(
            &mut r,
            truncated.len() as u64,
            boundary,
            dir.path(),
            1024,
            1024,
            &session,
        )
        .unwrap_err();
        assert!(matches!(err, UploadError::BadRequest(_)));
        assert!(fs::read_dir(dir.path()).unwrap().next().is_none());

        // Oversized per-file limit (first file commits, second fails -> all-or-nothing).
        let two = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"one.txt\"\r\n\r\nabc\r\n\
             --{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"two.txt\"\r\n\r\n0123456789\r\n--{boundary}--\r\n"
        );
        let mut r = two.as_bytes();
        let err = process_multipart(
            &mut r,
            two.len() as u64,
            boundary,
            dir.path(),
            1024,
            5,
            &session,
        )
        .unwrap_err();
        assert!(matches!(err, UploadError::TooLarge(_)));
        assert!(fs::read_dir(dir.path()).unwrap().next().is_none());
        let _ = good;
    }

    #[test]
    fn multipart_handles_boundary_split_across_reads() {
        struct Chunked<'a> {
            data: &'a [u8],
            pos: usize,
            step: usize,
        }
        impl Read for Chunked<'_> {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                let left = self.data.len().saturating_sub(self.pos);
                let n = left.min(self.step).min(buf.len());
                buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
                self.pos += n;
                Ok(n)
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let session = Arc::new(Mutex::new(PairingSession::new().unwrap()));
        let boundary = "XYZ";
        let body = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"split.bin\"\r\n\r\nabc\r\n--{boundary}def--{boundary}\r\n\r\n--{boundary}--\r\n"
        );
        // Note: embedded `\r\n--XYZdef` is a false boundary and must remain data.
        let mut reader = Chunked {
            data: body.as_bytes(),
            pos: 0,
            step: 3,
        };
        let files = process_multipart(
            &mut reader,
            body.len() as u64,
            boundary,
            dir.path(),
            1024,
            1024,
            &session,
        )
        .unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(
            fs::read(dir.path().join("split.bin")).unwrap(),
            b"abc\r\n--XYZdef--XYZ\r\n"
        );
    }

    #[test]
    fn http_loopback_upload_and_replay_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let receiver = Arc::new(HttpReceiver::new(0, dir.path().to_path_buf(), 1024 * 1024).unwrap());
        let port = receiver.port();
        let token = receiver.token_string().unwrap();
        let addr = receiver.receiver_addr();
        assert!(addr.starts_with("127.0.0.1:"));
        assert!(!receiver.is_lan_exposed());

        let runner = Arc::clone(&receiver);
        let handle = std::thread::spawn(move || runner.run());
        // Allow the accept loop to start.
        std::thread::sleep(Duration::from_millis(80));

        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let boundary = "LOOP";
        let body = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"files\"; filename=\"loop.txt\"\r\n\r\nloop body\r\n--{boundary}--\r\n"
        );
        let req = format!(
            "POST /upload?token={token} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: multipart/form-data; boundary={boundary}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(req.as_bytes()).unwrap();
        let mut resp = String::new();
        stream.read_to_string(&mut resp).unwrap();
        assert!(resp.starts_with("HTTP/1.1 200 OK"), "response: {resp}");
        assert_eq!(fs::read(dir.path().join("loop.txt")).unwrap(), b"loop body");

        // Replay with the consumed token must be rejected.
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let req2 = format!(
            "GET /status?token={token} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(req2.as_bytes()).unwrap();
        let mut resp2 = String::new();
        stream.read_to_string(&mut resp2).unwrap();
        assert!(resp2.starts_with("HTTP/1.1 410"), "response: {resp2}");

        // Invalid token must be rejected.
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .write_all(b"GET /cancel?token=deadbeef HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut resp3 = String::new();
        stream.read_to_string(&mut resp3).unwrap();
        assert!(resp3.starts_with("HTTP/1.1 403"), "response: {resp3}");

        receiver.stop();
        handle.join().unwrap().unwrap();
        let _ = token;
    }

    #[test]
    fn http_stop_terminates_run() {
        let dir = tempfile::tempdir().unwrap();
        let receiver = Arc::new(HttpReceiver::new(0, dir.path().to_path_buf(), 1024).unwrap());
        let r2 = Arc::clone(&receiver);
        let handle = std::thread::spawn(move || r2.run());
        std::thread::sleep(Duration::from_millis(60));
        receiver.stop();
        handle.join().unwrap().unwrap();
    }
}
