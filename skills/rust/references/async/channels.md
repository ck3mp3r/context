# Async Channels

Which Tokio channel to reach for, and how a channel system stays layered. Tasks live in `references/async/tasks.md`; shutdown in `references/async/shutdown.md`.

## Channel selection

| Channel | Shape | Use when |
|---|---|---|
| `mpsc` | many senders, one receiver | a queue of work items or events in order |
| `oneshot` | one sender, one receiver | a single reply to one request |
| `watch` | many receivers, latest value only | a flag or config where readers need the newest value |
| `broadcast` | many senders, many receivers, every value | a signal or event every subscriber must see |

A bounded `mpsc` channel (`mpsc::channel(n)`) applies backpressure. An unbounded channel grows without limit; use one only where the producer already has a bound.

```rust
let (tx, mut rx) = mpsc::channel(32);
while let Some(job) = rx.recv().await {
    handle(job).await?;
}
```

A `oneshot` carries one reply. The request holds the sender; the worker takes it and answers.

```rust
let (reply_tx, reply_rx) = oneshot::channel();
worker.request(Request { reply: reply_tx }).await?;
let answer = reply_rx.await.ok_or("worker dropped the reply")?;
```

A `watch` holds the latest value. A new subscriber reads the current value first.

```rust
let (state_tx, state_rx) = watch::channel(Status::Idle);
state_tx.send(Status::Busy)?;
let current = state_rx.borrow().clone();
```

A `broadcast` gives every subscriber every value. A slow subscriber gets `RecvError::Lagged` and misses values.

```rust
let (event_tx, mut event_rx) = broadcast::channel(64);
while let Ok(event) = event_rx.recv().await {
    handle(event).await?;
}
```

- `mpsc` closes when every sender drops. `recv` then returns `None`.
- A `watch` send fails when no receiver exists; that failure is a signal, not a bug.
- A `broadcast` overflow is a design signal: raise the buffer or drop the slow subscriber on purpose.
- A reply channel that no one reads is a `closed` error; treat it as a cancelled request.

## Three-level event and channel design

A channel system has three levels. Each level has one job.

- Level 1, the event base: a backend-agnostic channel facade with application-owned errors. No use case names live here.
- Level 2, the use-case aliases: one type alias per use case. The topology choice lives in one place.
- Level 3, the domain types: endpoint types with domain methods. They own the error translation from level 1.

A domain type does not leak a level 1 error type. Translate at the boundary.

```rust
// Level 1 - the channel facade, backend-agnostic, with its own error type
pub struct MpscTx<M>(mpsc::Sender<M>);

#[derive(Debug, thiserror::Error)]
pub enum ChannelError {
    #[error("channel closed")]
    Closed,
}

impl<M> MpscTx<M> {
    pub async fn send(&self, msg: M) -> Result<(), ChannelError> {
        self.0.send(msg).await.map_err(|_| ChannelError::Closed)
    }
}

// Level 2 - one alias per use case; the topology lives here only
pub type JobTx = MpscTx<JobEvent>;

// Level 3 - the domain endpoint; the method owns the error translation
pub struct JobEndpoint {
    tx: JobTx,
}

#[derive(Debug, thiserror::Error)]
pub enum JobError {
    #[error("job queue unavailable")]
    Unavailable,
}

impl JobEndpoint {
    pub async fn submit(&self, job: Job) -> Result<(), JobError> {
        self.tx
            .send(JobEvent::Submitted(job))
            .await
            .map_err(|_| JobError::Unavailable)
    }
}
```

- A caller at level 3 never sees `ChannelError`.
- Changing the backend happens at level 1 only. The level 2 aliases stay the same.
- A new use case adds a level 2 alias and a level 3 type. It does not add a raw `.send()` call site.
