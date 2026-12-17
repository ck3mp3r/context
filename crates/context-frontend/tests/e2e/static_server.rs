//! The loopback server: `dist/` files, the stubbed API, and the request log.
//!
//! It also owns the stub state one served request reads: the re-stubbable update answers, the row
//! order switches, and the responses the harness parks.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::fixture::{API_PREFIX, WS_PATH};
use crate::stub_data::route;
use crate::update_stub::UpdateStub;
use crate::websocket::{WebSocketSlot, WebSocketStub};

/// Serves `dist/`, the stubbed API, and the websocket stub from one loopback port the OS assigns.
///
/// The server runs on its own thread inside this test process, so it cannot
/// outlive the run: `Drop` stops the accept loop and joins the thread.
pub(crate) struct StaticServer {
    pub(crate) addr: SocketAddr,
    /// Every request target the server answered, in arrival order, query string included: the
    /// boot-fetch and per-request witness.
    requests: Arc<Mutex<Vec<String>>>,
    /// The mutable update stub: the pill re-reads `/update/status` after every announcement.
    update: Arc<UpdateStub>,
    /// The page's websocket, answered from this server's own listener.
    socket: WebSocketSlot,
    shutdown: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl StaticServer {
    pub(crate) fn start(dist: PathBuf) -> Self {
        let listener =
            TcpListener::bind("127.0.0.1:0").expect("the e2e harness should bind a loopback port");
        listener
            .set_nonblocking(true)
            .expect("the e2e listener should switch to non-blocking mode");
        let addr = listener
            .local_addr()
            .expect("the bound listener should report its address");

        let shutdown = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&shutdown);
        let requests = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&requests);
        let update = Arc::new(UpdateStub::new());
        let stub = Arc::clone(&update);
        let socket = WebSocketSlot::new();
        let slot = socket.clone();
        let thread = thread::spawn(move || {
            let stubs = Stubs { update: &stub };
            accept_loop(listener, &dist, &log, stubs, &stop, &slot)
        });

        Self {
            addr,
            requests,
            update,
            socket,
            shutdown,
            thread: Some(thread),
        }
    }

    /// The websocket handle for this server's origin.
    ///
    /// The debug bundle derives its URL from the page's own location, so the stub answers `/dev/ws`
    /// on the same port as the app instead of pinning one of its own.
    pub(crate) fn socket(&self) -> WebSocketStub {
        WebSocketStub {
            addr: self.addr,
            slot: self.socket.clone(),
        }
    }

    /// Re-stub the state `GET /update/status` reports.
    pub(crate) fn set_update_status(
        &self,
        status: &str,
        candidate: Option<&str>,
        message: Option<&str>,
    ) {
        self.update.set_status(status, candidate, message);
    }

    /// Re-stub the answer `POST /update/restart` gives.
    pub(crate) fn set_restart_status(&self, status: u16) {
        self.update.set_restart_status(status);
    }

    pub(crate) fn origin(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// How many requests this server answered for one exact path, since the run started.
    ///
    /// A request whose target carries a query string still counts for its path, so a caller that
    /// names no query counts every request for that path regardless of its filters.
    pub(crate) fn calls(&self, path: &str) -> usize {
        let with_query = format!("{path}?");
        self.requests
            .lock()
            .map(|log| {
                log.iter()
                    .filter(|target| *target == path || target.starts_with(&with_query))
                    .count()
            })
            .unwrap_or_default()
    }

    /// How many requests this server answered for one API path, since the run started.
    pub(crate) fn api_calls(&self, path: &str) -> usize {
        self.calls(&format!("{API_PREFIX}{path}"))
    }

    /// How many requests this server answered for one API path whose target also carries `needle`,
    /// which tells one filtered request from another for the same path.
    pub(crate) fn api_calls_containing(&self, path: &str, needle: &str) -> usize {
        let prefix = format!("{API_PREFIX}{path}?");
        self.requests
            .lock()
            .map(|log| {
                log.iter()
                    .filter(|target| target.starts_with(&prefix) && target.contains(needle))
                    .count()
            })
            .unwrap_or_default()
    }
}

impl Drop for StaticServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(handle) = self.thread.take()
            && handle.join().is_err()
        {
            eprintln!("e2e static server thread panicked during teardown");
        }
    }
}

pub(crate) fn accept_loop(
    listener: TcpListener,
    dist: &Path,
    requests: &Mutex<Vec<String>>,
    stubs: Stubs<'_>,
    stop: &AtomicBool,
    socket: &WebSocketSlot,
) {
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => serve_connection(stream, dist, requests, stubs, socket),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(2));
            }
            Err(error) => {
                eprintln!("e2e static server stopped accepting: {error}");
                return;
            }
        }
    }
}

pub(crate) fn serve_connection(
    mut stream: TcpStream,
    dist: &Path,
    requests: &Mutex<Vec<String>>,
    stubs: Stubs<'_>,
    socket: &WebSocketSlot,
) {
    // A socket accepted from a non-blocking listener inherits the flag, and a
    // non-blocking `write_all` fails with EWOULDBLOCK once the send buffer is
    // full, which truncates every large asset.
    if stream.set_nonblocking(false).is_err() {
        return;
    }

    let Some(head) = read_request(&stream) else {
        return;
    };
    let path = head.target.split('?').next().unwrap_or("/");

    // The page dials this path on the origin that served it, so the upgrade happens here, on the
    // one port the harness bound.
    if path == WS_PATH {
        socket.accept(stream, head.websocket_key.as_deref());
        return;
    }

    if let Ok(mut log) = requests.lock() {
        log.push(head.target.clone());
    }

    let response = route(&head.target, dist, stubs);
    write_response(&mut stream, response);
    close_gracefully(&mut stream);
}

/// One request head: its target, and the handshake key a websocket upgrade carries.
pub(crate) struct RequestHead {
    target: String,
    websocket_key: Option<String>,
}

/// Reads the request head and drains the body, so closing the socket cannot
/// reset the connection and truncate the response the browser is reading.
pub(crate) fn read_request(stream: &TcpStream) -> Option<RequestHead> {
    let mut reader = BufReader::new(stream);

    let mut request_line = String::new();
    if reader.read_line(&mut request_line).is_err() {
        return None;
    }

    let mut parts = request_line.split_whitespace();
    parts.next()?;
    let target = parts.next()?.to_string();

    let mut body_len = 0;
    let mut websocket_key = None;
    let mut header = String::new();
    loop {
        header.clear();
        let read = reader.read_line(&mut header).ok()?;
        if read == 0 || header == "\r\n" || header == "\n" {
            break;
        }
        let Some((name, value)) = header.split_once(':') else {
            continue;
        };
        if name.eq_ignore_ascii_case("content-length") {
            body_len = value.trim().parse().unwrap_or(0);
        }
        if name.eq_ignore_ascii_case("sec-websocket-key") {
            websocket_key = Some(value.trim().to_string());
        }
    }

    if body_len > 0 {
        let mut body = vec![0u8; body_len];
        reader.read_exact(&mut body).ok()?;
    }

    Some(RequestHead {
        target,
        websocket_key,
    })
}

/// Half-closes the connection and drains the peer's side, so the kernel does
/// not answer our close with a reset that discards the queued response.
pub(crate) fn close_gracefully(stream: &mut TcpStream) {
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));

    let mut sink = [0u8; 1024];
    loop {
        match stream.read(&mut sink) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
    }
}

pub(crate) struct Response {
    status: u16,
    content_type: &'static str,
    body: Vec<u8>,
}

impl Response {
    pub(crate) fn json(status: u16, body: &str) -> Self {
        Self {
            status,
            content_type: "application/json",
            body: body.as_bytes().to_vec(),
        }
    }

    pub(crate) fn text(status: u16, body: &str) -> Self {
        Self {
            status,
            content_type: "text/plain; charset=utf-8",
            body: body.as_bytes().to_vec(),
        }
    }

    pub(crate) fn file(path: &Path) -> Self {
        let Ok(body) = fs::read(path) else {
            return Self::text(500, "e2e stub: dist file unreadable");
        };
        Self {
            status: 200,
            content_type: content_type(path),
            body,
        }
    }
}

pub(crate) fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("svg") => "image/svg+xml",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
}

pub(crate) fn write_response(stream: &mut TcpStream, response: Response) {
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        response.status,
        reason_phrase(response.status),
        response.content_type,
        response.body.len()
    );

    if stream.write_all(head.as_bytes()).is_err() {
        return;
    }
    let _ = stream.write_all(&response.body);
    let _ = stream.flush();
}

pub(crate) fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        404 => "Not Found",
        409 => "Conflict",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Error",
    }
}

pub(crate) fn static_response(dist: &Path, path: &str) -> Response {
    let index = dist.join("index.html");
    let relative = path.trim_start_matches('/');

    if relative.is_empty() {
        return Response::file(&index);
    }
    if relative.split('/').any(|segment| segment == "..") {
        return Response::text(404, "e2e stub: path escapes the dist directory");
    }

    let candidate = dist.join(relative);
    if candidate.is_file() {
        return Response::file(&candidate);
    }

    // Client-side routes have no file of their own: hand back the SPA shell.
    Response::file(&index)
}

/// The stubs one served request reads: the answers the harness re-stubs while a scenario runs.
#[derive(Clone, Copy)]
pub(crate) struct Stubs<'a> {
    /// The mutable update stub: the pill re-reads `/update/status` after every announcement.
    pub(crate) update: &'a UpdateStub,
}
