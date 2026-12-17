# Spec Quality

## Requirements Smells and Banned Words

These make specs untestable or ambiguous. Do not use them.

| Smell | Example | Why it fails | Fix |
|-------|---------|-------------|-----|
| Subjective language | "clean error handling" | Who defines clean? | State the exact behavior: "return HTTP 422 with a JSON error body" |
| Ambiguous adverbs | "respond quickly" | No threshold | State the metric: "respond in less than 500 ms" |
| Ambiguous adjectives | "appropriate status code" | Which code? | Name the code: "HTTP 422" |
| Superlatives | "best performance" | Unmeasurable | State the target: "p99 latency < 200 ms" |
| Negative statements | "do not fail" | What does success look like? | Write the positive: "THE API SHALL return HTTP 201" |
| Comparative phrases | "faster than before" | Baseline undefined | State the absolute target |
| Non-verifiable terms | "user-friendly", "performant" | No test exists | State the measurable property |
| Open-ended lists | "etc.", "and so on" | Incomplete | List all items or reference a section |
| Vague references | "see parent task", "see note for the spec" | Agent may not read it | Put the spec in the task description; notes are for research only |
| "should" / "may" | "should return 200" | Requirement or suggestion? | Use SHALL for requirements, CAN for capability |
| No file path | "update the handlers" | Agent must search | Name the file: `src/api/v1/tasks.rs` |
| No verification command | "run the tests" | Agent must discover commands | Write: `cargo test --lib api::v1::tasks_test` |

Additional banned words:

| Banned | Why | Replace with |
|--------|-----|-------------|
| `correct` | Circular — correct means "meets criteria" | State the expected behavior. |
| `reasonable` | Subjective | State the threshold or limit. |
| `as needed` | When is it needed? | State the trigger condition. |
| `if necessary` | Who decides necessity? | State the condition or remove. |
| `crucial`, `testament to` | Inflated significance | State the fact (SKILL.md §1.11). |
| `studies show` | Vague attribution | Name the source or delete the claim. |
| `it is important to note` | Filler aside | Delete it. State the thing. |

## Quality Checklist

Before transitioning a task to `todo`, verify it passes this checklist. Each item is yes/no.

**Decomposition (INVEST)**
- [ ] Independent — can be done without blocking on another task (or dependency noted with task ID)
- [ ] Small — completable in one session by a developer agent
- [ ] Testable — every criterion has a binary outcome and a verification command
- [ ] Single layer — the task touches one layer only (DB, or API, or CLI, or MCP — not multiple)
- [ ] File count — the task modifies 5 or fewer files
- [ ] Criteria count — the task has 8 or fewer acceptance criteria
- [ ] Description length — the description is under ~7,000 characters (if the draft is longer, decompose into parent + subtasks)

**Spec completeness**
- [ ] OBJECTIVE is one sentence, max 20 words, names actor + action + result
- [ ] CONTEXT includes all facts the agent needs (current behavior, root cause for bugs, constraints, dependencies) — no research required
- [ ] FILES is a table (File | Symbol/region | What changes); symbols over line numbers, line numbers only as optional hints
- [ ] PATTERNS lists every convention (error types, test macros, response formats, naming, imports, module structure, route registration)
- [ ] SCOPE lists what is included AND what is excluded
- [ ] CRITERIA uses EARS notation for every criterion, with exact system names from the codebase
- [ ] For bugfix tasks: criteria cover fix and regression prevention (SHALL CONTINUE TO); the defect lives once in CONTEXT
- [ ] VERIFICATION gives one exact command per criterion
- [ ] For bugfix tasks: verification includes reproduce, fix, and no-regression steps
- [ ] TL;DR opens the spec: one sentence, max 20 words
- [ ] Each code change carries a fenced before-and-after block; no code change described as prose
- [ ] For bugfix tasks: the defect is stated once in CONTEXT; CRITERIA and VERIFICATION reference it, no defect criterion
- [ ] The spec favors tables and code; a draft over ~100 lines of prose is decomposed, not compressed

**Spec quality**
- [ ] No subjective language, ambiguous adverbs, or superlatives
- [ ] No negative statements where a positive is possible
- [ ] No "should" or "may" — use SHALL or CAN
- [ ] No "etc." or open-ended lists
- [ ] No "see parent task" or "see note for the spec" — the spec is in the description; notes are for research
- [ ] Each criterion is unambiguous (one interpretation)
- [ ] Criteria are consistent with each other (no contradictions)
- [ ] Criteria are feasible with the stated files and patterns

## Task Set Refinement

The quality checklist above validates each task in isolation. Before transitioning any task to `todo`, run a refinement pass over the full task set — the parent task and all its subtasks, or all tasks in a task list. This pass checks the tasks as a whole, not individually. Issues found here are invisible when checking tasks one by one.

Refinement checks:

1. **Cross-task file conflicts.** Two or more tasks modify the same file:line with conflicting changes. If task A adds a validation check at `src/api/v1/tasks.rs:42` and task B replaces the handler at `src/api/v1/tasks.rs:42`, one overwrites the other. Resolve by merging into one task or splitting the line ranges so they do not overlap.

2. **Scope coverage.** The union of all subtask scopes equals the parent task scope. No subtask covers work outside the parent scope. No part of the parent scope is left unassigned. If the parent says "add task CRUD" and subtasks cover create, read, update but not delete, the set is incomplete — add a subtask or narrow the parent scope.

3. **Dependency consistency.** If task B depends on task A: B's CONTEXT references A's task ID, B's priority is lower than A's (A = 1, B = 2), and A's output is described in B's CONTEXT (what A produces that B consumes). If no dependency exists, the tasks are independent and can run in any order or in parallel.

4. **Edge case coverage.** The task set covers failure modes, boundary conditions, and concurrent access scenarios for the parent scope. If the parent scope involves an API endpoint, the set includes tasks or criteria for: empty input, invalid input, maximum input size, concurrent requests, and the error response for each. If an edge case is out of scope, the parent task SCOPE lists it as EXCLUDED.

5. **Criterion consistency across tasks.** No two tasks have criteria that contradict each other. If task A says "THE API SHALL return HTTP 201" and task B says "THE API SHALL return HTTP 200" for the same endpoint and condition, one is wrong. Resolve before transitioning.

Run refinement after all tasks in the set pass the individual quality checklist. If refinement finds issues, fix the affected tasks and re-run the individual checklist on them, then re-run refinement. Transition tasks to `todo` only when both passes are clean.
