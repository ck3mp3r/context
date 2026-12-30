# Async Tasks

How to spawn, bound, and await Tokio tasks. Channels live in `references/async/channels.md`; shutdown in `references/async/shutdown.md`; crate error enums in `references/design/code-style.md`.

## Spawn discipline

- Never block the runtime. A blocking sleep, blocking file I/O, or a blocking lock inside an async task stalls every task on that worker thread.
- Never hold a lock across an `.await`. A `std::sync` guard does not cross a suspension point. Take `tokio::sync::Mutex` when the lock spans an await, and keep the critical section short.
- Do not spawn unboundedly. Every spawn has a bound: a `JoinSet` with a limit, a `Semaphore` permit, or a fixed set of long-lived workers.
- Every spawned future is `Send`. A value that is not `Send` and lives across an await makes the whole future not `Send`, and the spawn fails to compile.

## Structured waiting with `JoinSet`

A `JoinSet` owns its tasks and awaits them together. The scope that owns the set owns the tasks.

```rust
let mut set = JoinSet::new();
for id in ids {
    set.spawn(fetch_one(id));
}

let mut rows = Vec::new();
while let Some(res) = set.join_next().await {
    rows.push(res.ok_or("task panicked")??);
}
```

- Drain the set before the scope ends. A dropped `JoinSet` aborts its tasks.
- Reap the error at the join site, so one failed task does not pass unnoticed.

## `select!`

`select!` waits on the first branch that completes and drops the other branches.

```rust
tokio::select! {
    msg = rx.recv() => handle(msg).await?,
    _ = token.cancelled() => break,
}
```

- Every branch is cancel-safe: dropping the future at an await point loses nothing. `Receiver::recv` and `CancellationToken::cancelled` are cancel-safe. A partially read stream or a half-written `write_all` is not.
- A `biased;` first line gives a priority order. Without it, the choice is random.
- An `else` branch runs when every other branch is disabled.

## Bounded concurrency

`buffer_unordered(n)` holds at most `n` futures in flight.

```rust
let mut stream = futures::stream::iter(ids)
    .map(|id| async move { fetch_one(id).await })
    .buffer_unordered(8);

while let Some(row) = stream.try_next().await? {
    rows.push(row);
}
```

A `Semaphore` bounds a fan-out that no single stream holds: take an `OwnedSemaphorePermit` before the work and drop it after.

## `Send` bounds

A generic future bound states the one it needs: `F: Future<Output = T> + Send + 'static`. A guard held across an await removes `Send` from the future. Close the block that holds it before the await.

```rust
// WRONG - the guard lives across the await
let row = store.get(state.lock().ok_or("poisoned lock")?.id()).await?;

// GOOD - the guard closes before the await
let id = { state.lock().ok_or("poisoned lock")?.id() };
let row = store.get(id).await?;
```

## Span instrumentation

A spawned task starts with no parent span. Attach the span to the future with `Instrument`; a `Span` guard held across an await attaches nothing.

```rust
let span = tracing::info_span!("fetch_one", %id);
set.spawn(fetch_one(id).instrument(span));
```

## Port traits and `#[async_trait]`

`#[async_trait]` boxes each future, so each call allocates. It stays permitted on port traits until those traits move to native async-fn-in-trait. Internal code stays generic over the trait, and the dispatch rule lives in `references/design/design-laws.md`.

## Resource guards: explicit `release`, not `Drop`

`Drop` cannot await. A `Drop` impl that calls `tokio::spawn` panics when it runs outside a runtime, because no runtime context is present. Give the guard an explicit `release` method.

```rust
// WRONG - Drop spawns the release and panics outside a runtime
impl Drop for Lease {
    fn drop(&mut self) {
        tokio::spawn(release_lease(self.id));
    }
}

// GOOD - the caller awaits the release, and Drop stays inert
impl Lease {
    pub async fn release(self) -> Result<(), LeaseError> {
        release_lease(self.id).await
    }
}
```

## Debugging tasks

The `console-subscriber` crate shows task poll times, wait times, and spawn locations for a running service. Add it behind a local debug build, not in a shipped binary.
