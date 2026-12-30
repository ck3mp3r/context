# Streams and I/O

Stream adapters, chunking, merging, and the idle-timeout law for streaming responses. Tasks live in `references/async/tasks.md`; the test-side check lives in `references/testing/doctrine.md`.

## Adapters and chunking

- `.map`, `.then`, `.filter_map`, and `.try_filter_map` transform items as they arrive.
- `.ready_chunks(n)` yields up to `n` items as soon as `n` are ready or the stream pauses.
- `.buffer_unordered(n)` runs `n` per-item futures at once and yields results in completion order.
- `futures::stream::select(a, b)` merges two streams; `select_all` merges many.
- `.try_next()` ends a fallible stream at the first error.

```rust
let mut chunks = lines.ready_chunks(64);
while let Some(batch) = chunks.next().await {
    store.write_batch(&batch).await?;
}
```

## Backpressure

An unbounded buffer turns a fast producer into unbounded memory. Every fan-out names its bound: `ready_chunks(n)`, `buffer_unordered(n)`, or a bounded channel.

## The idle-timeout law

A streaming response gets an idle timeout, never a deadline.

```rust
// WRONG - a fixed deadline kills a long but active stream
let response = client.get(url).timeout(Duration::from_secs(30)).send().await?;

// GOOD - the idle timeout sits on the client builder and resets on each received chunk
let client = reqwest::Client::builder()
    .read_timeout(Duration::from_secs(30))
    .build()?;
let response = client.get(url).send().await?;
```

- `read_timeout()` is a `ClientBuilder` setting. It applies to each read, resets when a chunk arrives, and fires only when no bytes arrive for the whole interval.
- `timeout()` on the request builder holds one deadline for the whole request. A stream that runs longer fails, even while data flows.
- The rule covers a WebSocket, an SSE feed, and a framed TCP stream: use the idle timeout of the transport.

The test-side check (a streaming test verifies the idle timeout, not a deadline) lives in `references/testing/doctrine.md`.

## Reading a chunked body

- Read one chunk at a time. Do not collect a whole body into memory when the caller can process chunks.
- On a parse error inside a chunk, end the stream at that chunk; the partial state is unusable.
- Bound the chunk size. A peer that sends one huge chunk is a resource attack.

## Merging streams

`futures::stream::select` and `select_all` are free functions; they keep the items of each stream in their own order. `merge` is a `tokio_stream::StreamExt` method and yields the union in arrival order.

```rust
let mut merged = futures::stream::select(events_a, events_b);
while let Some(event) = merged.next().await {
    handle(event).await?;
}
```

A merged stream ends when every input has ended.
