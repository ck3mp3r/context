# Recipes — Copy-Paste Patterns

Generic Rust test patterns. Names are placeholders — wire them to your crate. The test tree and the `#[path]` wiring live in `references/testing/layout.md`; the runner and the gates live in `references/testing/gates.md`.

## 1. Dependency in through a trait (the DI core)

Dependencies enter through a trait taken by the constructor; the fake lives in the test file; the test asserts observable results, not internals.

```rust
// production code (src/)
pub trait Store {
    fn load(&self, key: &str) -> Result<Vec<u8>, StoreError>;
}

pub struct Service<S: Store> {
    store: S,
}

impl<S: Store> Service<S> {
    pub fn new(store: S) -> Self {
        Self { store }
    }

    pub fn load(&self, key: &str) -> Result<Vec<u8>, StoreError> {
        self.store.load(key)
    }
}
```

```rust
// test file — the fake
struct FakeStore(Vec<u8>);

impl Store for FakeStore {
    fn load(&self, _key: &str) -> Result<Vec<u8>, StoreError> {
        Ok(self.0.clone())
    }
}

struct FailingStore;

impl Store for FailingStore {
    fn load(&self, _key: &str) -> Result<Vec<u8>, StoreError> {
        Err(StoreError::Unavailable)
    }
}

#[test]
fn test_service_loads_via_store() -> Result<(), StoreError> {
    let service = Service::new(FakeStore(b"payload".to_vec()));
    let got = service.load("k1")?;
    assert_eq!(got, b"payload");
    Ok(())
}

#[test]
fn test_service_propagates_store_failure() -> Result<(), StoreError> {
    let service = Service::new(FailingStore);
    assert!(matches!(service.load("k1"), Err(StoreError::Unavailable)));
    Ok(())
}
```

Notes:

- Generic `Service<S: Store>` gives static dispatch; the `dyn` exceptions live in `references/design/design-laws.md`.
- Controlled outcomes (the `FailingStore` case) are the main value of fakes: exercise error paths that real dependencies cannot trigger on demand.

## 2. Tokio time control (no real sleeps)

```rust
use std::time::Duration;

#[tokio::test]
async fn test_retry_timer_fires() -> Result<(), tokio::task::JoinError> {
    tokio::time::pause();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();

    let task = tokio::spawn(async move {
        // code under test sleeps real durations — the paused clock makes them instant
        tokio::time::sleep(Duration::from_secs(60)).await;
        tx.send(true).ok();
    });

    tokio::time::advance(Duration::from_secs(60)).await;
    task.await?;

    assert_eq!(rx.recv().await, Some(true));
    Ok(())
}
```

Notes:

- With a paused clock, a 60-second sleep is deterministic and instant. In paused mode the runtime auto-advances time when otherwise idle; explicit `advance` fires pending timers deterministically.
- `#[tokio::test]` alone runs on the current-thread runtime. That is the exception to the doctrine default of a multi-thread runtime: `tokio::time::pause()` panics on a multi-thread runtime.
- The test returns the `JoinError` of the spawned task — the concrete error of the code under test.
- `pause()` and `advance()` need tokio's `test-util` feature:

```toml
[dev-dependencies.tokio]
version = "1"
features = ["test-util"]
```

## 3. Doc test that stays green

```rust
/// Parses a host:port pair.
///
/// ```
/// let (host, port) = parse_endpoint("localhost:8080")?;
/// assert_eq!(host, "localhost");
/// # Ok::<(), std::io::Error>(())
/// ```
```

Note: nextest skips doctests — cover them with `cargo test --doc` in CI or pre-push.

## 4. CLI black-box test with assert_cmd

Spawn the built binary, feed stdin, assert on stdout/stderr and exit code. Integration tier — each test is a real process spawn.

```rust
use assert_cmd::Command;
use predicates::str::contains;

#[test]
fn test_cli_json_output() -> Result<(), assert_cmd::cargo::CargoError> {
    Command::cargo_bin(env!("CARGO_PKG_NAME"))?
        .arg("--output=json")
        .write_stdin("input line\n")
        .assert()
        .success()
        .stdout(contains("\"count\":"));
    Ok(())
}

#[test]
fn test_cli_rejects_bad_input() -> Result<(), assert_cmd::cargo::CargoError> {
    Command::cargo_bin(env!("CARGO_PKG_NAME"))?
        .arg("--input=/nonexistent")
        .assert()
        .failure()
        .stderr(contains("no such file"));
    Ok(())
}
```

Notes:

- `cargo_bin` resolves the current crate's binary target by name.
- Spawns real processes — keep these in the integration tier behind a feature gate if default runs must stay fast.
- Use `.timeout(Duration::from_secs(10))` for hangs, but prefer fixing the hang.

## 5. Integration gate behind a feature

Slow modules sit behind a cargo feature so the default run stays fast.

```rust
// WRONG - the module resolves to src/slow_tests.rs: test code in a production file
#[cfg(test)]
mod slow_tests;

// GOOD - the feature gates the module, and #[path] points at the crate-root test tree
#[cfg(all(test, feature = "integration"))]
#[path = "../test/slow_tests.rs"]
mod slow_tests;
```

```bash
cargo nextest run --workspace --features integration # integration tier
```

Notes:

- Declare the gate in `Cargo.toml` as `[features] integration = []`.
- The `#[path]` count follows the declaring file's depth under `src/`; see `references/testing/layout.md`.
- A dev-dependency used only inside the gated configuration stays declared normally. Cargo reports no error for it.
- Doctests are a separate step: `cargo test --doc`.

## 6. One temporary directory per test

Each test creates its own directory and lets it drop at the end.

```rust
// WRONG - one process-global directory shared by every test process
static DIR: OnceLock<TempDir> = OnceLock::new();

// GOOD - the test owns its directory
let dir = TempDir::new()?;
```

A process-global `Once` runs once per test process under a per-process runner, and every process wipes the directory the others still use. When the code under test reads a process-global base path, the test sets that path to its own directory and clears it afterwards.

## 7. Unique ids for parallel safety

A fixed id collides when the suite runs in parallel. Take a fresh id from the crate's shared id helper; it returns a fresh hex id on each call.

```rust
// WRONG - every test writes the same row
let id = "test-1";

// GOOD - one fresh id per test
let id = new_test_id();
let name = format!("test-{id}");
```

Use the id in the test data and in any name the test derives from it.

## 8. Fixture paths from the crate directory

A fixture path starts at the crate directory, never at one machine's filesystem. `env!("CARGO_MANIFEST_DIR")` is the crate root, so a fixture path starts at `test/testdata/`.

```rust
// WRONG - an absolute path from one machine
let path = "/home/dev/project/test/testdata/input.txt";

// GOOD - rooted at the crate directory at compile time
let path = format!("{}/test/testdata/input.txt", env!("CARGO_MANIFEST_DIR"));
```

## Sources

- doc.rust-lang.org/book/ch11-00-testing.html — Writing Automated Tests
- doc.rust-lang.org/book/ch11-03-test-organization.html — Test Organization
- docs.rs/assert_cmd — assert_cmd API
- tokio.rs — tokio time control (`pause`, `advance`)
