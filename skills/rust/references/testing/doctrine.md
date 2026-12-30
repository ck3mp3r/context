# Test Doctrine

What a test asserts, what it must never assert, and the ban on test-only code. Layout and wiring live in `references/testing/layout.md`; gates in `references/testing/gates.md`; tools in `references/testing/toolbox.md`.

## Behavior, not implementation

A test asserts an observable outcome: a return value, persisted state, or output produced through the abstraction the code targets. A test that reads private state tests the implementation, not the behavior.

A test calls the same public API that production code calls. If the public API cannot express the check, the API is missing a method. Add the method and let production call it too.

## Dependencies enter through traits

Every external effect enters through a trait taken in a constructor. Production passes the real type; a test passes a substitute. A constructor that hardcodes an I/O call leaves the test two bad options: a slow integration test, or a `#[cfg(test)]` backdoor, which is banned. The `dyn` boundary rule lives in `references/design/design-laws.md`.

## No test-only code in production

Production code is every `.rs` file outside the test tree.

```rust
// WRONG - a test-only accessor in a production file
impl Item {
    pub(crate) fn raw_value(&self) -> &str { &self.value }
}

// GOOD - a public method that production also calls
impl Item {
    pub fn is_stale(&self, now: Instant) -> bool { self.seen_at <= now }
}
```

- No `#[cfg(test)]` on a `fn` in a production file. Only the `mod` declaration for a test module carries it.
- No test-only accessor. No `pub(crate)` field or method added so tests can peek.
- No test code in `src/`: test modules, mocks, fakes, and fixtures live in the test tree.
- A pre-existing violation is still a violation. Report it; do not fix it inline on an unrelated task.

## `unwrap()` and `expect()` in tests

The ban covers test and example code: no `unwrap()`, no `expect()`, no panic on a result. Use `?`, `assert!(matches!(...))`, or a named error path.

```rust
// WRONG - a panic in place of a stated check
let outcome = store.get(id).unwrap();

// GOOD - the outcome carries the reason for the failure
let outcome = store.get(id)?;
assert!(matches!(outcome, Some(_)));
```

Deviation: a repository that allows an exception, such as `.expect()` in test code, records it in its own `AGENTS.md`. The strict ban stands everywhere else.

## Banned anti-patterns

Each pattern below asserts what the compiler already enforces. It inflates the test count and proves nothing.

```rust
// WRONG - the bound holds or the crate does not compile
fn assert_send<T: Send>() {}
#[test]
fn probe() { assert_send::<Store>(); }

// GOOD - call the function and assert the result
#[test]
fn get_returns_none_for_a_missing_id() {
    assert!(store.get(missing_id()).is_none());
}
```

- No compile-time trait-bound probe: no `assert_send::<T>()`, no `assert_sync::<T>()`, no `assert_<Trait>` variant.
- No test that only asserts a type implements a trait, with no call and no result check.
- No empty or trivial body. No test that only checks a constant.
- No test that re-checks a compiler guarantee: `Send`, `Sync`, `Unpin`, `Clone`, `Default`, trait bounds.

## What every test does

- One test proves one behavior, and its name states that behavior.
- Every test calls at least one function and asserts at least one observable result.
- A behavioral test fails when the implementation is wrong and passes when it is right. A test that passes either way is not a test.
- An async test runs on a multi-thread runtime: `#[tokio::test(flavor = "multi_thread")]`. The exception is a test that pauses tokio time: it runs on the current-thread runtime, because `pause()` panics on a multi-thread runtime.
- A streaming test verifies the idle timeout, not a deadline. It advances the clock through a gap and then sends one more chunk.
- No real sleep: pause the clock and advance it.
- A test does not depend on shared process state: environment variables, working directory, globals, signal handlers. A test that changes process state takes a serial guard and restores the value.
