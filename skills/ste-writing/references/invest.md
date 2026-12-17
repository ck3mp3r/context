# Task Decomposition

A task that can be completed by a developer agent in one session is the right size. A task that cannot is too large. Break it into subtasks before writing any spec.

## Signals That a Task Is Too Large

- More than one layer (database + API, server + CLI, MCP + REST). Each layer gets its own subtask.
- More than 5 files. If it spans multiple modules or crates, decompose.
- The description would exceed ~7,000 characters. Estimate the length before writing the full spec.
- More than 8 acceptance criteria. Each criterion adds implementation and test work. Split by concern.
- Fixes a bug AND adds a feature. These are different concerns. Separate them.
- More than ~100 lines of prose outside code blocks and tables. Prefer tables and code. A draft like this is under-decomposed, not under-compressed.

**Hard rule:** never create a task whose description approaches 10,000 characters. That is a decomposition failure, not a compression exercise. Split the work into a parent task plus subtasks, and give each subtask its own complete spec. Never trim a bloated spec to squeeze it in.

## Rule: Break Down, Do Not Externalize Specs

If a spec does not fit in the `description` field, the task is too large — break it into subtasks. Do not put the spec in a note: a spec split from its task is a spec the agent will not read.

Notes are for research. The task description consumes the research and presents it as a self-contained spec. Tasks small enough to spec in their description are tasks small enough for a developer agent to complete in one session.

## INVEST Criteria

Before writing a spec, decompose the work into tasks that pass all six INVEST checks:

| Criterion | Question | If no... |
|-----------|----------|----------|
| **Independent** | Can this task be done without waiting on another? | Split out the dependency, or order with priority and mark the dependency in CONTEXT |
| **Negotiable** | Is the spec open to the agent choosing implementation details within scope? | Over-specify only what must be fixed; leave the rest to the agent |
| **Valuable** | Does completing this task produce a verifiable result? | Merge it into a parent task — it is not a standalone unit |
| **Estimable** | Can the agent assess effort from the spec alone? | Add missing context (files, patterns, complexity) |
| **Small** | Can the agent complete it in one session? | Break into smaller subtasks |
| **Testable** | Does each criterion have a binary pass/fail and a verification command? | Rewrite criteria using EARS (see [ears.md](ears.md)) |

## How to Decompose

1. Write the parent task with a summary objective and scope (no implementation detail)
2. Identify the independent units of work (INVEST: Independent + Small)
3. Create one subtask per unit (parent_id = parent task)
4. Write a complete spec in each subtask's description field
5. Each subtask spec must be self-contained — an agent can pick any subtask and start coding
6. Order subtasks with priority (1 = first, 5 = last) if they have dependencies
7. If subtask B depends on subtask A, note the dependency in subtask B's CONTEXT with the task ID

A subtask spec must not say "see parent task for context". If the subtask needs context, the context goes in the subtask's own description. The parent task is a summary for tracking, not a dependency for implementation.
