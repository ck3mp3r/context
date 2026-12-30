---
name: rust
description: Rust code quality for any Rust task — always-on laws plus routes into reference files for API design, testing, and async. Use when designing a Rust API, a trait, or a constructor, reviewing Rust code for clippy or idiom findings, writing or reviewing tests, choosing a Rust test tool, wiring a test gate, or working with Tokio tasks, channels, streams, or shutdown.
license: MIT
metadata:
  author: ck3mp3r
---

# Rust

Every law below holds for every Rust task. The router table names the reference file to read for the work at hand.

## Laws

1. Clippy and `fmt` join the same gate as tests; `#[allow]` is never the fix.
2. No `unwrap()` or `expect()`; a poisoned lock recovers through one owner method with `lock().unwrap_or_else(|e| e.into_inner())`.
3. No test-only code in production.
4. Static dispatch; a justified `dyn` names its constraint at the site.
5. No file over 500 lines.
6. Behavior lives on the data owner; names describe behavior, never shape.
7. Async: never block the runtime; never hold a lock across an `await`; do not spawn unboundedly; every spawned future is `Send`; long streams get an idle timeout, never a deadline; the loop end is the only exit tail; errors cross a boundary as a crate error enum, not `anyhow` in a library.

## Router

| Task | Read |
|---|---|
| Designing an API, a trait, a constructor | references/design/design-laws.md, references/design/code-style.md |
| Reviewing for clippy or idiom findings | references/design/api-guidelines.md, references/design/idioms.md |
| Writing or reviewing tests | references/testing/doctrine.md, references/testing/layout.md |
| Choosing a test tool | references/testing/toolbox.md |
| Deciding unit vs integration test, wiring a gate | references/testing/gates.md |
| Tokio tasks, channels, streams, or shutdown | references/async/* |
