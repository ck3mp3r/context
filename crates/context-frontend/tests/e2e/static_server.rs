//! The loopback server: `dist/` files, the stubbed API, and the request log.
//!
//! It also owns the stub state one served request reads: the re-stubbable update answers, the row
//! order switches, and the responses the harness parks.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::fixture::{API_PREFIX, UI_TIMEOUT, WS_PATH};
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
    /// The one-shot parked response a scenario orders two in-flight reads with.
    park: Park,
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
        let requests = Arc::new(Mutex::new(Vec::new()));
        let update = Arc::new(UpdateStub::new());
        let socket = WebSocketSlot::new();
        let park = Park::new();

        let shared = Shared {
            dist,
            requests: Arc::clone(&requests),
            update: Arc::clone(&update),
            socket: socket.clone(),
            stop: Arc::clone(&shutdown),
            park: park.clone(),
        };
        let thread = thread::spawn(move || accept_loop(listener, shared));

        Self {
            addr,
            requests,
            update,
            socket,
            park,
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

    /// Parks the first request whose target carries every needle, and holds its response until
    /// [`Self::release_parked`].
    ///
    /// The park is one-shot: the request that takes it clears it, so a later request for the same
    /// target is served at once and the release order stays the scenario's to choose.
    pub(crate) fn park_next(&self, needles: &[&str]) {
        self.park.arm(needles);
    }

    /// Waits until the armed park holds its request, so a scenario knows the parked read is in
    /// flight before it triggers the read that overtakes it.
    pub(crate) fn wait_for_parked(&self) {
        self.park.wait_until_parked();
    }

    /// Releases the parked response, so the request it holds completes.
    pub(crate) fn release_parked(&self) {
        self.park.release();
    }
}

impl Drop for StaticServer {
    fn drop(&mut self) {
        // A parked response holds a connection thread: releasing it before the teardown keeps a
        // scenario that failed mid-race from leaving that thread waiting.
        self.park.release();
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(handle) = self.thread.take()
            && handle.join().is_err()
        {
            eprintln!("e2e static server thread panicked during teardown");
        }
    }
}

/// The state every served connection reads: the `dist` tree, the request log, the stubs, the socket
/// slot, the shutdown flag, and the one-shot park.
#[derive(Clone)]
pub(crate) struct Shared {
    dist: PathBuf,
    requests: Arc<Mutex<Vec<String>>>,
    update: Arc<UpdateStub>,
    socket: WebSocketSlot,
    stop: Arc<AtomicBool>,
    park: Park,
}

pub(crate) fn accept_loop(listener: TcpListener, shared: Shared) {
    while !shared.stop.load(Ordering::Relaxed) {
        match listener.accept() {
            // One thread per connection: a response a scenario parks occupies its own connection,
            // so the serial accept loop keeps serving every other request in the run.
            Ok((stream, _)) => {
                let connection = shared.clone();
                if let Err(error) = thread::Builder::new()
                    .name("e2e-connection".to_string())
                    .spawn(move || serve_connection(stream, connection))
                {
                    eprintln!("e2e static server could not serve a connection: {error}");
                }
            }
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

pub(crate) fn serve_connection(mut stream: TcpStream, shared: Shared) {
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
        shared.socket.accept(stream, head.websocket_key.as_deref());
        return;
    }

    if let Ok(mut log) = shared.requests.lock() {
        log.push(head.target.clone());
    }

    // A scenario that parks this response holds it here, after the request is logged, so the
    // request log names it while the column still waits for its page.
    shared.park.hold(&head.target);

    let response = route(
        &head.target,
        &shared.dist,
        Stubs {
            update: &shared.update,
        },
    );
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

/// The one-shot parked response: the next request whose target carries every armed needle waits
/// here until the scenario releases it.
///
/// A park is how a scenario orders two reads of one column. The harness arms it, triggers the first
/// read, waits for that read to arrive, and only then starts the read that overtakes it: without a
/// park the two responses race, and the order they land in decides what the pins read.
#[derive(Clone)]
pub(crate) struct Park {
    /// The armed needles, whether the park took its request, and whether the scenario released it.
    state: Arc<(Mutex<ParkState>, Condvar)>,
}

/// The park's state, guarded by one mutex so arming, taking, and releasing stay one decision each.
#[derive(Default)]
struct ParkState {
    needles: Vec<String>,
    parked: bool,
    released: bool,
}

impl Park {
    pub(crate) fn new() -> Self {
        Self {
            state: Arc::new((Mutex::new(ParkState::default()), Condvar::new())),
        }
    }

    /// Arms the park for the next request that carries every needle, clearing any earlier one.
    fn arm(&self, needles: &[&str]) {
        let (lock, _) = &*self.state;
        let mut state = lock
            .lock()
            .expect("the park's state should not be poisoned");
        state.needles = needles.iter().map(|needle| needle.to_string()).collect();
        state.parked = false;
        state.released = false;
    }

    /// Holds this request's response while the park is armed for its target, and returns once the
    /// scenario released it.
    fn hold(&self, target: &str) {
        let (lock, ready) = &*self.state;
        let mut state = lock
            .lock()
            .expect("the park's state should not be poisoned");
        let armed = !state.needles.is_empty()
            && state
                .needles
                .iter()
                .all(|needle| target.contains(needle.as_str()));
        if !armed {
            return;
        }
        state.needles.clear();
        state.parked = true;
        ready.notify_all();
        while !state.released {
            state = ready
                .wait(state)
                .expect("the park's state should not be poisoned");
        }
    }

    /// Waits until the armed park holds its request, and fails the run when no request reaches it.
    fn wait_until_parked(&self) {
        let (lock, ready) = &*self.state;
        let mut state = lock
            .lock()
            .expect("the park's state should not be poisoned");
        let deadline = Instant::now() + UI_TIMEOUT;
        while !state.parked {
            assert!(
                Instant::now() < deadline,
                "no request reached the armed park within {UI_TIMEOUT:?}"
            );
            state = ready
                .wait_timeout(state, Duration::from_millis(25))
                .expect("the park's state should not be poisoned")
                .0;
        }
    }

    /// Releases the parked response, and keeps every later hold released, so no connection waits
    /// on a run that has moved past the race.
    fn release(&self) {
        let (lock, ready) = &*self.state;
        let mut state = lock
            .lock()
            .expect("the park's state should not be poisoned");
        state.released = true;
        ready.notify_all();
    }
}
