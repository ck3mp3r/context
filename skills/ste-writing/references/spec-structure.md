# Task Spec Structure

A developer-ready task is a task whose `title` and `description` fields give a developer agent everything it needs to start coding immediately — no research, no codebase search, no doc reading. The agent reads the task, opens the referenced files, and writes code.

**The spec author does the research. The developer agent does the implementation.**

## What Goes Where

A task has two fields the agent reads: `title` and `description`. A note has `title`, `content`, `tags`, and `parent_id`. A parent task has subtasks linked via `parent_id`.

**Task `title`**: 3-7 words. The action and the result. No filler words ("fix", "implement", "add" are acceptable; "task for", "work on", "handle" are not). The title is the summary the agent reads first and what appears in task lists.

**Task `description`**: The complete spec. The OBJECTIVE, CONTEXT, FILES, PATTERNS, SCOPE, CRITERIA, and VERIFICATION sections (structure below). Nothing is omitted, nothing is referenced externally. The description is self-contained.

**Research note**: Findings from the spec author's research. File paths discovered, function behavior observed, root causes traced, patterns identified, codebase structure mapped, relevant snippets, links to external docs. The note is the raw material. Tag it with the project and reference it from the task description CONTEXT with the note ID. The note is not read by the developer agent — the spec author reads it and distills the findings into the task description.

**Parent task `description`**: The summary objective and scope only. No FILES, PATTERNS, CRITERIA, or VERIFICATION. The parent task tracks the overall goal; its subtasks contain the implementation specs. A parent description has OBJECTIVE and SCOPE — nothing else.

**Subtask `description`**: The complete spec — same structure as a standalone task spec. Each subtask is self-contained. CONTEXT includes findings distilled from the research note, not a reference to it. If subtask B depends on subtask A, the dependency and A's task ID go in subtask B's CONTEXT.

## Spec Structure

Put this in the task `description` field. Every section is mandatory unless marked optional. Feature tasks and bugfix tasks share the same sections but differ in CRITERIA and VERIFICATION content (see [ears.md](ears.md)).

```markdown
## OBJECTIVE
One sentence: what the task accomplishes and why. Max 20 words. Name the actor, the action, and the result.

## CONTEXT
Facts the agent needs. Do not make the agent discover these.
- What the current code does: relevant functions, their behavior, with file:line references
- Why the change is needed: for bugs, the root cause (what input or state triggers the defect, what code path produces the wrong result, why); for features, the user or system need
- Constraints: performance thresholds, compatibility requirements, API contracts that must not break, data formats that must remain stable
- Dependencies on other tasks (if any), with task IDs and what the dependency is

## FILES
Exact file paths the agent will read or modify. For each file: the path, the line number, what is at that location, and what about it changes (or stays the same for regression targets).
- src/api/v1/tasks.rs:42 — REST create_task handler; validates title and calls repo; add empty-title validation before repo call
- test/api/v1/tasks.rs — unit tests for the task handlers in the crate-root test/ tree; add a test for empty-title rejection
- src/db/sqlite/task.rs:118 — TaskRepository::create; inserts row; no changes, must continue to accept non-empty titles

## PATTERNS
How the codebase does this kind of work. The agent follows these, not new patterns. List every convention the agent must follow.
- Error handling: return DbError::Validation { message } for input errors (see src/db/error.rs)
- Test style: #[tokio::test(flavor = "multi_thread")], in-memory SQLite, unit tests in the crate-root test/ tree (filenames drop the _test suffix; mod names keep it)
- Response format: axum::Json with crate::api::v1::types structs
- Naming: snake_case functions, PascalCase types
- Imports: use crate:: prefix for internal modules
- Module structure: handlers in src/api/v1/, repos in src/db/sqlite/, types in src/api/v1/types.rs
- Route registration: add handler to routes::create_router in src/api/v1/routes.rs

## SCOPE
INCLUDED:
- <what the task covers>
EXCLUDED:
- <what the task does not cover — be explicit about edges>

## CRITERIA
Acceptance criteria using EARS notation (see ears.md). Each is a single condition that is true or false after the task.

For feature tasks:
- WHEN <trigger>, THE <system> SHALL <response>
- WHILE <state>, THE <system> SHALL <response>
- IF <error condition>, THEN THE <system> SHALL <response>

For bugfix tasks, include all three categories:
- Defect (current wrong behavior): WHEN <trigger>, THE <system> <incorrect behavior> — documents the bug
- Fix (expected behavior): WHEN <trigger>, THE <system> SHALL <correct behavior> — documents the fix
- Regression prevention (unchanged behavior): WHEN <trigger>, THE <system> SHALL CONTINUE TO <existing behavior> — documents what must not break

## VERIFICATION
One command or step per criterion. The agent runs these to confirm done.

For feature tasks:
- <command that triggers the criterion's condition and asserts the SHALL response>

For bugfix tasks, verify in this order:
- Reproduce: <command that triggers the defect and shows the wrong behavior exists before the fix>
- Fix: <command that triggers the same condition and shows the correct behavior after the fix>
- No regression: <command that runs the existing test suite for the affected module and shows all pass>
```

The `<system>` in EARS is the specific component, endpoint, function, or module the criterion applies to. Use the exact name from the codebase: `THE API`, `THE TaskRepository::create function`, `THE REST create_task handler`. Do not use generic names like "the system" or "the application".

## Whitespace Rulings

Paragraphs, bullet lists, and headings follow these or the spec clumps into a wall of text:
- One blank line before and after every heading.
- One blank line between a heading and its first line of body text.
- One blank line between the last line of a section and the next heading.
- One blank line between consecutive list items only when it aids reading — otherwise one item per line in a single list block.
- Body paragraphs: max 6 sentences per paragraph, blank line between paragraphs. Never merge two topics into one paragraph.
- Each bullet item is one line with one item. Never glue list items with semicolons onto one line.

## Rules

1. **Name exact files and line numbers.** Write `src/api/v1/tasks.rs:42`, not "the create function". The agent must not guess locations or search for symbols.
2. **Describe what is at each file location.** For every file in FILES: what the code currently does at that line, and what changes (or stays the same for regression targets). The agent must not read the file to understand what's there before starting.
3. **State every convention.** Do not write "follow existing patterns". List the actual patterns: error types, test macros, response formats, naming rules, import conventions, module structure, route registration. The agent must not read neighboring files to discover conventions.
4. **Describe bugs precisely.** Do not write "fix the bug". Write: the trigger (input or state), the incorrect behavior, the expected behavior, the file:line of the defect, the root cause (why the code produces the wrong result).
5. **Include regression prevention for bugfix tasks.** For every bugfix, list the behavior that must not change. Use EARS: WHEN <trigger>, THE <system> SHALL CONTINUE TO <existing behavior>. The agent must verify no regression.
6. **Give exact verification commands.** Do not write "run the tests". Write `cargo test --lib api::v1::tasks_test`. The agent must not figure out commands.
7. **Reference code, do not copy code.** Write `src/api/v1/tasks.rs:42` so the agent reads the real code. Pasted snippets go stale.
8. **Use EARS for criteria.** Every criterion starts with WHEN, WHILE, WHERE, IF...THEN, or no keyword (ubiquitous), followed by THE `<system>` SHALL. No exceptions.
9. **Name the system in EARS.** Use the exact component name from the codebase: `THE REST create_task handler`, `THE TaskRepository::create function`, `THE POST /api/v1/tasks endpoint`. Do not use generic names like "the system".
10. **List what is out of scope.** Scope creep is the top cause of unintended changes. State what the agent must not touch.
11. **If the spec does not fit, the task is too big.** Break it into subtasks (see [invest.md](invest.md)). Each subtask gets its own complete spec in its own `description` field.
