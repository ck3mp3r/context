# Test Gates

The cross-crate mock gate, the test runner and its profiles, and the command shape of the review gate. What a test asserts lives in `references/testing/doctrine.md`; the test tree lives in `references/testing/layout.md`.

## Cross-crate mocks behind a `testing` feature

A crate that provides a trait for mocking generates the mock only when a feature is on. The feature is named `testing`.

```toml
[features]
testing = ["dep:mockall"]

[dependencies]
mockall = { version = "0.15", optional = true }

[dev-dependencies]
my-crate = { path = ".", features = ["testing"] }
```

The trait is gated on the same feature:

```rust
#[cfg(feature = "testing")]
use mockall::automock;

#[cfg_attr(feature = "testing", automock)]
pub trait Store {
    fn get(&self, id: &str) -> Result<Option<Row>, StoreError>;
}
```

- A same-crate mock uses `#[cfg_attr(test, automock)]` and needs no feature.
- A consumer crate enables `testing` in its own `[dev-dependencies]` only. The feature never moves into the shipped dependency set.
- One feature name, `testing`, is used across the workspace, so one enablement pattern covers every crate that provides a mock.

## Runner and profiles

`cargo nextest run --workspace` is the primary test command. nextest runs each test in its own process, so a test that depends on another test's process state fails.

- The `ci` profile sets no retries and writes a JUnit report.
- Doctests are a separate step: `cargo test --doc`. nextest does not run doctests.
- A focused run names one crate or one test with nextest filtersets, not a hand-rolled filter.

## All-features gate

`--all-targets` does not compile test code behind `#[cfg(feature = "testing")]`. When a change touches a feature-gated trait, mock, or test module, run the full battery:

```bash
cargo clippy --all-features --all-targets
cargo nextest run --workspace --all-features
cargo test --doc --all-features
```

## Review gate

Clippy joins the test gate. Workspace lints deny warnings, so the command takes no `-D warnings` flag:

```bash
cargo clippy --all-targets
cargo nextest run --workspace
cargo test --doc
```

- `cargo fmt -- --check` joins the same gate.
- A clippy warning is a bug report. Fix the code; do not add `#[allow]`.
- The full suite runs before a commit. A red suite never commits.
- A benchmark comparison is not part of the pass/fail gate.
