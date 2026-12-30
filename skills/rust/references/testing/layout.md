# Test Layout

Where a test file lives, how the source module declares it, and how a large test file splits. What a test asserts lives in `references/testing/doctrine.md`.

## Crate-root `test/` tree

Unit tests live in a `test/` directory at the crate root. The tree mirrors `src/`.

```
<crate>/
├── src/
│   ├── lib.rs
│   ├── store.rs
│   └── store/
│       └── mod.rs
└── test/
    ├── store.rs
    └── store/
        └── test.rs
```

- No `*_test.rs` file sits next to production code in `src/`.
- A test file covers one module.
- Support files (helpers, fixtures, fakes) live in `test/` too. Code that production also calls is production code and stays in `src/`.

## Filenames

Drop the `_test` suffix from the filename. Keep it in the `mod` name. The module name is independent of the filename.

| Production file | Test file | `mod` name |
|---|---|---|
| `src/store.rs` | `test/store.rs` | `mod store_test` |
| `src/store/mod.rs` | `test/store/test.rs` | `mod mod_test` |
| `tests/foo.rs` | integration binary | target name `foo` |

- A multi-file module puts its own-file tests in `test/<mod>/test.rs`, never `test/<mod>/mod.rs`.
- The pair `src/store.rs` plus `test/store/test.rs` is forbidden.

## `#[path]` wiring

The source module declares each test module with `#[cfg(test)]` and a `#[path]` attribute. `#[path]` resolves relative to the declaring file, so the path escapes `src/`.

```rust
// <crate>/src/lib.rs
#[cfg(test)]
#[path = "../test/store.rs"]
mod store_test;
```

The `../` count follows the depth of the declaring file under `src/`:

| Declaring file | `#[path]` |
|---|---|
| `src/lib.rs` or `src/foo.rs` | `#[path = "../test/foo.rs"]` |
| `src/foo/mod.rs` | `#[path = "../../test/foo/bar.rs"]` |
| `src/foo/bar/mod.rs` | `#[path = "../../../test/foo/bar/baz.rs"]` |

```rust
// WRONG - resolves to src/test/store.rs, not the crate-root test/ directory
#[path = "test/store.rs"]
mod store_test;
```

A split test file gets one `#[cfg(test)]` module declaration per file.

## Integration binaries

Cross-crate integration tests stay in the crate's `tests/` directory as cargo test binaries. Each `tests/*.rs` file is its own binary; the target name is the file stem. Filenames drop the `_test` suffix here too: `tests/foo.rs`, never `tests/foo_test.rs`. Integration binaries run under the same test runner and do not move into `test/`.

## 500-line split

No production source file and no test file is over 500 lines.

When a file reaches the limit, split it into topical submodules in a subdirectory of the same name.

```
src/session.rs      ->  src/session/mod.rs
                        src/session/lifecycle.rs
                        src/session/cancel.rs
                        src/session/support.rs
```

- Shared support code stays in `support.rs`.
- The `mod` declarations and the re-exports live in the new `mod.rs`.
- A test file splits the same way: `test/session.rs` becomes `test/session/lifecycle.rs`, `test/session/cancel.rs`, and `test/session/support.rs`. Each split file gets its own `#[cfg(test)]` plus `#[path]` declaration in the source module.

## One temporary directory per test

A test owns its temporary directory. It creates the directory, uses it, and lets it drop at the end.

```rust
// WRONG - one process-global directory shared by every test
static DIR: OnceLock<TempDir> = OnceLock::new();

// GOOD - the test owns its directory
let dir = TempDir::new()?;
```

A process-global `Once` fails under a per-process runner: every test process runs the setup and wipes the directory the other processes still use. When the code under test reads a process-global base path, the test sets that path to its own directory and clears it afterwards. The same rule holds for database handles: a test opens its own in-memory database and runs the migrations.
