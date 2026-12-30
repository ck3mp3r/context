# Code Style

The mechanical rules: constructors, file order and regions, module files, errors, lock poisoning, edition syntax, and the lint gate. Design shape lives in `references/design/design-laws.md`.

## Constructors

Fluid API conventions (rust10x):
- `Default` for an empty sync constructor. Do not write `new() -> Self` with no arguments.
- `new(...)` for the primary constructor with obvious common arguments.
- `from_...(...)` for a secondary constructor.
- `with_...(self, ...) -> Self` for a chainable setter. Consume `self`; do not take `&mut self`.
- `append_...(self, ...)` adds one item. `append_...s(self, ...)` takes an `IntoIterator`.
- `set_...(&mut self, ...)` sets a property in place.
- Take `impl Into<...>` for constructor and setter parameters.
- Use a separate `Builder` struct with `.build()` only when construction is complex, needs validation, or can fail.

## File order and regions

Order the items of a source file:
1. Primary public types
2. Supporting public types
3. Public functions
4. Public inherent impls, grouped by purpose: constructors, chainable setters, accessors
5. Trait impls, each in its own `impl` block
6. Private support functions and types
7. Tests

Regions mark the meaningful sections: `Types`, `Froms`, `Support`, `Tests`. Group `From` impls in a `Froms` region. Put private helpers in a `Support` region. Do not open a region for every `impl` block. Add regions to new files only, never as a drive-by change to an existing file.

## Module files

`mod.rs` holds module declarations and re-exports; the implementation lives in its own file. Order: declarations, test modules, re-exports. Do not add region comments to a `mod.rs`.

## Errors

One `thiserror` enum per crate in `error.rs`, with a `pub type Result<T>` alias re-exported from the crate root. Add a named variant for each failure mode: no generic string variant sits on top. A catch-all variant is permitted only when it carries context, a descriptive field plus `#[source]` or a diagnostic code. External error types sit below a marker comment. Production code does not panic.

```rust
// WRONG - a string catch-all hides the failure mode, and the enum lives per module
#[derive(Error, Debug)]
pub enum Error {
    #[error("{0}")]
    Other(String),
}

// GOOD - one enum per crate, a named variant per failure mode, externals below the marker
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("Entity not found: {entity_type} with id '{id}'")]
    NotFound { entity_type: String, id: String },

    // -- Externals
    #[error("Database error")]
    Sqlx(#[from] sqlx::Error),
}

pub type StoreResult<T> = Result<T, StoreError>;
```

Put `#[source]` on a field that wraps an external error. Write a `From` impl when the conversion needs logic. Re-export the enum and the alias from the crate root.

Two alternates for a whole crate, one line each: `miette` for diagnostic codes and help text; `anyhow` for the CLI and application layers only, never in a library.

## Lock poisoning

Poison recovery lives in one owner method. No bare `.lock().unwrap()` at a call site.

```rust
// WRONG - a panic at each call site
let guard = state.lock().unwrap();

// GOOD - one owner method recovers the poisoned lock
impl State {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}
```

## Edition 2024 syntax

Use the edition 2024 forms:
- if-let chains: `if let Some(x) = foo && x > 0 { ... }`
- `let ... else` for the early exit
- no `ref` bindings; match ergonomics bind the value
- inline format args: `println!("{name}")`
- char-set and slice patterns: `line.trim_start_matches([' ', '\t'])`

```rust
// WRONG - nested `if` and a positional format arg
if let Some(x) = foo {
    if x > 0 { println!("{}", x); }
}

// GOOD - one if-let chain and an inline format arg
if let Some(x) = foo && x > 0 { println!("{x}"); }
```

An edition 2021 crate defers one form: if-let chains. The other rules apply on both editions.

## `#[allow(...)]` is never the fix

A clippy warning is a bug report. Fix the code.

```rust
// WRONG - the warning stays, the evidence disappears
#[allow(clippy::needless_pass_by_value)]
fn handle(params: Params) { ... }

// GOOD - take the borrow the lint asks for
fn handle(params: &Params) { ... }
```

The one permitted exception is `#[allow(dead_code)]` on a test helper that is intentionally unused. Deleting the helper is better.
