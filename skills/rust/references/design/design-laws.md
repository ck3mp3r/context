# Design Laws

The laws that decide the shape of a Rust design: who owns the data, which dispatch, where behavior lives, and how a name reads. Syntax and error types live in `references/design/code-style.md`; the test side lives in `references/testing/doctrine.md`.

## Ownership and composition

Data has one owner. A function takes a borrow when the caller keeps the value. It takes ownership when the callee keeps the value.

Compose a type from its parts. Do not fake inheritance through `Deref`.

```rust
// WRONG - a wrapper that fakes inheritance
struct Stack(Vec<i32>);
impl std::ops::Deref for Stack {
    type Target = Vec<i32>;
    fn deref(&self) -> &Vec<i32> { &self.0 }
}

// GOOD - composition with the methods the type supports
struct Stack(Vec<i32>);
impl Stack {
    fn push(&mut self, value: i32) { self.0.push(value); }
    fn pop(&mut self) -> Option<i32> { self.0.pop() }
}
```

## Static dispatch

A generic parameter gives static dispatch. Use generics on every internal boundary. A trait object is the exception, not the default.

```rust
// WRONG - a trait object in internal code
struct Service { repo: Box<dyn Store> }

// GOOD - a generic parameter
struct Service<R: Store> { repo: R }
```

This file owns the `dyn` rule. A trait object is permitted only at a boundary to a crate that the code does not control:

- a framework API demands it (an object-safe tool registry, a protocol handler boundary);
- a mock library generates it (mockall mocks).

At a permitted site, one comment names the constraint. The exception inventory of a repository stays in that repository's `AGENTS.md`, not in this skill.

`Send` and `Sync` hold for every type that can hold them. A generic bound states the one it needs: `T: Send + 'static`.

## Behavior on the data owner

Behavior lives on the type that owns the data. A method on the owner replaces a free function that reaches into the fields. The owner keeps the invariant; every caller stays out of the fields.

```rust
// WRONG - a free function reaches into another type's data
fn item_label(item: &Item) -> &str { &item.label }

// GOOD - the owner holds the accessor
impl Item {
    fn label(&self) -> &str { &self.label }
}
```

## Dependency inversion

Every external effect enters through a trait taken in a constructor: database, network, filesystem, clock, keychain. Production code passes the real type; a test passes a substitute. This is a testability requirement, not an architecture diagram concern. A constructor that hardcodes an I/O call leaves the test with two bad options: a slow integration test, or a `#[cfg(test)]` backdoor, which is banned.

```rust
// WRONG - the constructor hardcodes the I/O source
impl Service { fn new() -> Self { Self { clock: SystemClock } } }

// GOOD - the trait enters through the constructor
impl<C: Clock> Service<C> { fn new(clock: C) -> Self { Self { clock } } }
```

## Naming

A name describes behavior, never shape. Do not name the container: no `Manager`, no `Helper`, no `Handler` unless the type handles something. Do not name the storage: `StringBuilder` names shape, `Label` names the value. A boolean method reads as a claim: `is_empty()`, `has_children()`.

```rust
// WRONG - the name states the data shape
struct StringHolder { value: String }
fn string_holder_len(h: &StringHolder) -> usize { h.value.len() }

// GOOD - the name states the behavior
struct Label(String);
impl Label {
    fn is_empty(&self) -> bool { self.0.is_empty() }
}
```
