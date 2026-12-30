# Shutdown

Cancellation tokens, broadcast shutdown, drain, the single exit tail, and the record-only signal handler. Channels live in `references/async/channels.md`.

## Cancellation token

One `CancellationToken` per subsystem. A task that must stop on its own gets a child token.

```rust
let token = CancellationToken::new();
let child = token.child_token();
let handle = tokio::spawn(async move {
    tokio::select! {
        _ = child.cancelled() => Ok(()),
        row = fetch_one(id) => row,
    }
});
token.cancel();
handle.await.ok_or("task panicked")??;
```

- `cancelled()` is cancel-safe, so it fits in a `select!` branch.
- A child token cancels with its parent. Cancelling a child leaves the parent live.
- A task checks the token at each await point, not inside a loop over an unbounded buffer.

## Broadcast shutdown

A long-lived worker set subscribes to one shutdown channel. Every worker sees the same signal.

```rust
let (shutdown_tx, _) = broadcast::channel::<()>(1);
let mut shutdown_rx = shutdown_tx.subscribe();

tokio::select! {
    _ = shutdown_rx.recv() => break,
    msg = inbox.recv() => handle(msg).await?,
}
```

- A `broadcast` shutdown reaches every worker; a `watch` flag reaches workers that read only the latest value.
- A slow worker that returns `Lagged` loses the values it missed, so a one-shot shutdown signal can be lost. Use a `watch` channel for latest-value state, or send the signal again until the worker acknowledges it.

## Drain

- Close the input side first, so no new work arrives.
- Wait for in-flight tasks inside the drain window: `join_next` in a `select!` against a timer.
- Abort what remains when the window closes, and report the count.
- A task that ignores cancellation blocks the drain. A task that hangs in a blocking call does not reach an await point at all.

## One exit tail

The loop end is the only exit tail. Every exit path leaves through the same code.

```rust
// WRONG - each site runs its own cleanup and returns
if quit {
    cleanup().await?;
    return Ok(());
}
if token.is_cancelled() {
    cleanup().await?;
    return Ok(());
}

// GOOD - one loop end, one tail
loop {
    tokio::select! {
        _ = token.cancelled() => break,
        msg = rx.recv() => handle(msg).await?,
    }
}
cleanup().await?;
```

## Record-only signal handlers

A signal handler records the request. It sets a flag or cancels a token. It does not run cleanup, and it does not exit.

```rust
// WRONG - the handler runs the whole shutdown
let flag = token.clone();
tokio::spawn(async move {
    tokio::signal::ctrl_c().await.ok();
    cleanup().await.ok();
    std::process::exit(0);
    flag.cancel();
});

// GOOD - the handler records the request; the loop polls the flag
let flag = token.clone();
tokio::spawn(async move {
    if tokio::signal::ctrl_c().await.is_ok() {
        flag.cancel();
    }
});
```

- The loop polls the flag on each tick, so the tick interval bounds the delay.
- Restore external state (the terminal, a cursor, raw mode) before the first fallible step of the tail. A failing drain then still leaves a usable terminal.
- `SIGKILL` cannot be caught. State that must survive it belongs in durable storage.
