---
name: context
description: Working effectively with the c5t context management tool via MCP. Use when managing projects, tasks, notes, or skills with c5t to avoid common pitfalls and follow correct workflows.
license: GPL-2.0
metadata:
  author: ck3mp3r
---

# c5t Context Management

c5t is a personal context manager for AI agents — projects, task lists, tasks, notes, repos, and skills, all accessible via MCP tools.

## Data Model

```
Project
└── Task Lists
    └── Tasks (max 1 level of subtasks)
└── Notes (hierarchical via parent_id)
└── Repos
└── Skills
```

All entity IDs are **8-character lowercase hex strings** (e.g. `a1b2c3d4`).

## Critical Rules

### Before Creating Anything

**Always check for existing entities before creating new ones:**

- Before `task_list_create` → call `task_list_list` to find an existing list
- Before `project_create` → call `project_list` to find an existing project
- Before `note_create` → call `note_list` to find an existing note to update

### Task Hierarchy

- Max **1 level deep**: tasks can have subtasks, subtasks cannot have subtasks
- This is enforced at the DB layer — attempts will return an error

### When to Break Tasks Into Subtasks

A task that fits one developer-agent session is the right size. When a task is too large, split it into subtasks before writing any spec. The sizing signals, INVEST criteria, and decomposition steps live in the `ste-writing` skill — load it and read `references/invest.md`.

### Task Transitions

State machine: two guards — `done` is reachable only from `review`, and `review` is reachable only from `in_progress`. Every other status change is allowed.

Key rules:
- **Same status**: a transition to the current status is a silent no-op
- **Review gate**: `done` requires the task to have passed through `review`, and `review` requires `in_progress`
- **In-flight subtasks**: a parent task cannot transition to `done` or `cancelled` while any subtask is still `todo`, `in_progress`, or `review` — transition or cancel the subtasks first
- **Parent promotion**: when a subtask transitions to `in_progress` or `review`, the response will remind you if the parent is still in `backlog` or `todo` — transition the parent to `in_progress`
- **Real-time updates**: transition a task to `in_progress` when you start it, and to `review` when you complete it — do not batch transitions

Allowed transitions:
| From | To |
|------|----|
| `backlog` | `todo`, `in_progress`, `cancelled` |
| `todo` | `backlog`, `in_progress`, `cancelled` |
| `in_progress` | `backlog`, `todo`, `review`, `cancelled` |
| `review` | `backlog`, `todo`, `in_progress`, `done`, `cancelled` |
| `done` | `backlog`, `todo`, `in_progress`, `cancelled` |
| `cancelled` | `backlog`, `todo`, `in_progress` |

### Task Workflow Pattern

```
1. task_list_list — find existing list or confirm none fits
2. task_list_create — only if no suitable list exists
3. task_create — add tasks with priority 1-5
4. task_create (parent_id=...) — add subtasks (1 level only)
5. task_transition → in_progress — when starting a task
6. task_transition → review — when your work is complete; the reviewer moves the task to `done`
7. task_list_stats_get — check progress
```

### Writing Tasks and Notes

When creating tasks, task descriptions, or notes, load the `ste-writing` skill (`skill("ste-writing")`) for all writing rules — prose, spec structure, EARS notation, INVEST decomposition, banned words, and the quality checklist. It applies to task descriptions, acceptance criteria, PR descriptions, and session notes.

## Context Selection at Delegation — Obligation of the Sender

Applies when you hand a task to a subagent (a *send*) and choose whether it continues an earlier conversation (*context id*) or starts fresh. Context selection happens at exactly one point: the delegator's send. The receiver cannot refuse a context and is never accountable for one. The discipline is the sender's alone.

- **Default: omit the context id.** Every send starts fresh.
- **A context id goes on the send in exactly two cases:**
  1. Resuming a still-in-flight task with the same agent.
  2. The task exists only to fix that agent's own output because a reviewer rejected it with findings.
- **Nothing else justifies continuation** — not the same branch, not the same workstream, not "it already has the repo loaded", not efficiency. The task spec and the delegation message carry all state.
- **Before every send, one check:** is this an in-flight resume or a reviewer-mandated self-fix? If neither, omit.
- **If a defect is later traced to a stale context, the failure is the sender's**, regardless of who executed the task.

**Two tasks count as related only when they share files and spec sections** — not branch, workstream, repository, or intent. Same workstream ≠ same context.

### What Context Reuse Costs (Sender-Side)

This section exists so the sender understands the cost of reuse. It is not a manual for receivers.

- A pattern verified in task N becomes settled knowledge in task N+2 without being re-derived — including patterns that were wrong all along. The failure is silent: you cannot feel what you stopped checking.
- Coverage verified on ONE path metastasizes into coverage assumed on ALL paths.
- A fresh context re-derives; a stale context remembers. Reviewers with fresh eyes catch what stale executors inherit.
- Token savings from reuse are trivial. One propagated defect costs a follow-up task, a review cycle, and trust. The asymmetry always resolves to fresh.

*Origin: five developer tasks chained in one context produced an unrunnable recorded pattern (`nu -c` invocation), a per-mode coverage blind spot (`turn_started`), and a rework cycle — all caught by fresh-eyes review, none by the stale executor.*

## Stop and Steer

Applies when an in-flight A2A task needs an amendment.

Do not *stack* a follow-up task. A stacked task waits for the original to finish. The original then completes with stale output. You must then send a rework task. That costs two tasks and one wasted run.

Instead, stop the in-flight task and steer it.

**Mechanics:**

1. Cancel the running task with `tasks_cancel`.
2. Re-send the amended requirement with `tasks_send`, using the same `contextId`.

Same context id keeps the agent's working state. The agent folds in the amendment. It does not start over. It does not finish wrong.

**Use it in exactly two cases:**

1. An amendment to an already-running A2A task is required.
2. You are directly told to "stop and steer".

**Anti-pattern — stacking:** queue a second task that waits for the original to finish and then redoes it. Never do this. The original finishes against the old requirement, and the second task pays again for work already done.

## Session Notes (Multi-Session Work)

For work spanning multiple sessions or surviving context compaction:

```
note_create(
  title="Session: <feature>",
  tags=["session", ...],
  project_ids=[...]   ← REQUIRED
)
```

- Tag the note with `session` — this makes it findable after context compaction
- Always link the note to a project via `project_ids`
- Keep the content under 10k characters
- After a context compaction: call `note_list(tags=["session"])` to restore state
- Reference task IDs in notes — do not duplicate task lists in markdown

## Notes

- Hierarchical via `parent_id` — use subnotes for detail, parent notes for summary
- Use `include_content: false` when you list notes to avoid context bloat
- **TOON format is the default** — `note_read` returns line-numbered content for accurate patching (use `format="json"` to opt out)
- **No H1 that duplicates the note title** — the note viewer renders the `title` field as the heading, so an H1 repeating it is omitted; start the content with body text and use `##` or lower for subsections

### Note Editing - CRITICAL

**Always read before editing** — the read mode determines what etag the edit validates against.

- **Full read** (no `ranges`, no `anchor`) → a whole-note `etag`
- **Range read** (`ranges: [{start, end}]`) → per-range `etags` + `etag_scope: "range"`
- **Anchor read** (`anchor: "## Foo"` or `anchor: "some unique text"`) → a section `etag` + `etag_scope: "section"` + `resolved_range`

**Anchor addressing is preferred** — it locates a section by heading (`## Foo`, 1-6 `#`) or a unique text line. A section etag binds only the section text, so inserting lines above the target does not invalidate it: anchor edits survive line shifts.

**Workflow (anchor):**
1. `note_read(anchor="## Foo")` → get the section, `resolved_range`, and section `etag`
2. `note_edit(patches=[{anchor: "## Foo", etag: "<section etag>", content: "..."}])`

**Workflow (line range):**
1. `note_read(ranges=[{start, end}])` → get those lines and a per-range `etag`
2. `note_edit(patches=[{start, end, etag: "<range etag>", content: "..."}])`

Each patch targets exactly one of `(start AND end)` XOR `anchor` — never both, never neither. A patch without an `etag` requires the whole-note `etag` (from a full read). Metadata-only edits (empty `patches`) need no `etag`.

**🚨 DANGER: Always batch multiple edits into a single `note_edit` call**

- **WRONG:** Multiple sequential `note_edit` calls with line numbers — they shift between calls.
- **CORRECT:** One `note_edit` with all patches (each carrying its own `etag` or `anchor`).

**Why:** Patches are applied in reverse order (bottom-up) automatically. Sequential calls let line numbers shift between calls, which edits the wrong lines. Anchor patches avoid this — the server re-resolves each anchor against current content.

## Sync

```
sync(operation="status")   — check state
sync(operation="export")   — commit snapshot
sync(operation="import")   — restore from git
```

## Common Mistakes to Avoid

- Creating a task list without calling `task_list_list` first
- Marking a parent task `done` before you transition or cancel all in-flight subtasks
- Nesting subtasks more than 1 level deep
- Batching status updates instead of transitioning each task in real-time
- Forgetting to promote a parent task to `in_progress` when you start subtask work
- Linking a session note without a `project_ids` value — the note becomes unfindable
- **Sending content patches without an etag (content patches need the whole-note etag from full note_read, or a per-patch range/section etag; metadata-only edits need no etag and no prior read)**
- **Making sequential `note_edit` calls instead of batching all patches in one call (causes line number misalignment)**