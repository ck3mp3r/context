//! One scenario's harness: the SPA build, the served origin, and the stack it runs on.

use std::future::Future;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use playwright_rs::{Browser, Page, Playwright};

use crate::fixture::READY_TIMEOUT;
use crate::static_server::StaticServer;
use crate::websocket::WebSocketStub;

/// Stack each scenario runs on.
///
/// The whole async state machine of one scenario lives in `block_on`'s frame, and a debug build
/// makes it big: a scenario body needs about 1 MiB before the deepest interaction runs. A libtest
/// test thread gets 2 MiB, so the harness sat close to its own limit and a rebuild could tip it
/// over. An explicit stack keeps the margin independent of the toolchain's frame sizes.
pub(crate) const HARNESS_STACK: usize = 32 * 1024 * 1024;

/// One scenario's server, browser, and page.
///
/// Every scenario starts its own server and browser, so no scenario reads or mutates another
/// scenario's session state. The fields drop in declaration order: the page and the browser first,
/// then `_playwright`, whose drop closes every browser the driver owns, including after a failing
/// scenario unwinds.
pub(crate) struct Harness {
    pub(crate) page: Page,
    pub(crate) browser: Browser,
    /// Kept alive for the whole scenario: dropping it shuts the driver and its browsers down.
    pub(crate) _playwright: Playwright,
    pub(crate) socket: WebSocketStub,
    pub(crate) server: StaticServer,
    pub(crate) origin: String,
}

impl Harness {
    /// Builds the SPA, serves `dist/`, and opens one page on it.
    async fn start() -> Self {
        let root = repo_root();
        build_spa_once(&root);

        let dist = root.join("crates/context-server/dist");
        let index = dist.join("index.html");
        assert!(
            index.is_file(),
            "trunk build did not emit {}: the SPA cannot be served",
            index.display()
        );

        // One ephemeral port carries the app and its websocket stub, so a preview holding 8080 is
        // a neighbour, not a collision.
        let server = StaticServer::start(dist);
        let socket = server.socket();
        let origin = server.origin();
        wait_for_origin(&server.addr, &origin);
        println!("e2e origin ready: {origin}");

        let playwright = Playwright::launch()
            .await
            .expect("Playwright driver should start");
        let browser = playwright
            .chromium()
            .launch()
            .await
            .expect("Chromium should launch (run the install-browsers example first)");
        let page = browser
            .new_page()
            .await
            .expect("browser should open a page");

        page.goto(&origin, None)
            .await
            .expect("the SPA origin should load in the browser");

        // The page dials the stub on mount. Waiting for that first socket here keeps the count a
        // scenario reads after its own reload settled, instead of counting the boot's connection
        // as the scenario's.
        socket.wait_for_connection_after(0);

        Self {
            page,
            browser,
            _playwright: playwright,
            socket,
            server,
            origin,
        }
    }
}

/// Runs one scenario on its own thread, runtime, server, and browser.
///
/// The panic message names the scenario, because a panic crosses a thread boundary and the name is
/// the only site identifier left in it.
pub(crate) fn run_scenario<F, Fut>(name: &'static str, scenario: F)
where
    F: FnOnce(Harness) -> Fut + Send + 'static,
    Fut: Future<Output = ()>,
{
    let thread = thread::Builder::new()
        .name(format!("spa-e2e-{name}"))
        .stack_size(HARNESS_STACK)
        .spawn(move || {
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("the e2e runtime should build")
                .block_on(async move {
                    let harness = Harness::start().await;
                    scenario(harness).await;
                });
        })
        .expect("the e2e harness thread should start");

    if thread.join().is_err() {
        panic!("the {name} e2e scenario panicked");
    }
}

pub(crate) fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the repository root should resolve from CARGO_MANIFEST_DIR")
}

/// Compile the app with trunk. A failure carries the tail of trunk's stderr.
pub(crate) fn build_spa(root: &Path) {
    let output = Command::new("trunk")
        .arg("build")
        .current_dir(root)
        .output()
        .unwrap_or_else(|error| panic!("`trunk build` could not start: {error}"));

    if output.status.success() {
        return;
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    let tail: Vec<&str> = stderr.lines().rev().take(20).collect();
    let tail: Vec<&str> = tail.into_iter().rev().collect();
    panic!(
        "`trunk build` failed ({}):\n{}",
        output.status,
        tail.join("\n")
    );
}

/// Builds the SPA once per process, because every scenario shares the one `dist/` tree.
///
/// A build per scenario would let one scenario rewrite `dist/` while another scenario serves it.
/// The flag stays false after a failed build, so every scenario reports trunk's own message
/// instead of inheriting a latch another scenario poisoned.
pub(crate) fn build_spa_once(root: &Path) {
    static BUILT: Mutex<bool> = Mutex::new(false);
    let mut built = BUILT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !*built {
        build_spa(root);
        *built = true;
    }
}

pub(crate) fn wait_for_origin(addr: &SocketAddr, origin: &str) {
    let deadline = Instant::now() + READY_TIMEOUT;
    while Instant::now() < deadline {
        if origin_answers(addr) {
            return;
        }
        thread::sleep(Duration::from_millis(25));
    }
    panic!("the origin {origin} did not answer within {READY_TIMEOUT:?}");
}

pub(crate) fn origin_answers(addr: &SocketAddr) -> bool {
    let Ok(mut stream) = TcpStream::connect_timeout(addr, Duration::from_millis(250)) else {
        return false;
    };
    if stream
        .set_read_timeout(Some(Duration::from_millis(500)))
        .is_err()
    {
        return false;
    }

    let request = format!("GET / HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    if stream.write_all(request.as_bytes()).is_err() {
        return false;
    }

    let mut head = [0u8; 32];
    match stream.read(&mut head) {
        Ok(read) => String::from_utf8_lossy(&head[..read]).starts_with("HTTP/1.1 200"),
        Err(_) => false,
    }
}
