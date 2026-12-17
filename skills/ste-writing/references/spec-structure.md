# Task Spec Structure

A developer-ready task is a task whose `title` and `description` fields give a developer agent everything it needs to start coding immediately — no research, no codebase search, no doc reading. The agent reads the task, opens the referenced files, and writes code.

**The spec author does the research. The developer agent does the implementation.**

## What Goes Where

A task has two fields the agent reads: `title` and `description`. A note has `title`, `content`, `tags`, and `parent_id`. A parent task has subtasks linked via `parent_id`.

**Task `title`**: 3-7 words. The action and the result. No filler words ("fix", "implement", "add" are acceptable; "task for", "work on", "handle" are not). The title is the summary the agent reads first and what appears in task lists.

**Task `description`**: The complete spec. The TL;DR, OBJECTIVE, CONTEXT, FILES, PATTERNS, SCOPE, CRITERIA, and VERIFICATION sections (structure below). Nothing is omitted, nothing is referenced externally. The description is self-contained.

**Research note**: Findings from the spec author's research. File paths discovered, function behavior observed, root causes traced, patterns identified, codebase structure mapped, relevant snippets, links to external docs. The note is the raw material. Tag it with the project and reference it from the task description CONTEXT with the note ID. The note is not read by the developer agent — the spec author reads it and distills the findings into the task description.

**Parent task `description`**: The summary objective and scope only. No FILES, PATTERNS, CRITERIA, or VERIFICATION. The parent task tracks the overall goal; its subtasks contain the implementation specs. A parent description has OBJECTIVE and SCOPE — nothing else.

**Subtask `description`**: The complete spec — same structure as a standalone task spec. Each subtask is self-contained. CONTEXT includes findings distilled from the research note, not a reference to it. If subtask B depends on subtask A, the dependency and A's task ID go in subtask B's CONTEXT.

## Spec Structure

Put this in the task `description` field. Every section is mandatory unless marked optional. Feature tasks and bugfix tasks share the same sections but differ in CRITERIA and VERIFICATION content (see [ears.md](ears.md)).

```markdown
## TL;DR
One sentence: the change and its outcome. Max 20 words. A reader who stops here still knows what the task does.

## OBJECTIVE
One sentence: what the task accomplishes and why. Max 20 words. Name the actor, the action, and the result.

## CONTEXT
Facts the agent needs. Do not make the agent discover these.
- What the current code does: relevant functions, their behavior, with file:line references
- Why the change is needed: for bugs, the root cause (what input or state triggers the defect, what code path produces the wrong result, why); for features, the user or system need
- Each code change in this task: one fenced before-and-after block (rule 7). The block sits with the bug or feature description it proves.
- Constraints: performance thresholds, compatibility requirements, API contracts that must not break, data formats that must remain stable
- Dependencies on other tasks (if any), with task IDs and what the dependency is

## FILES
The files the agent will read or modify, as a table. Three columns:

| File | Symbol/region | What changes |
|------|---------------|--------------|
| src/api/v1/tasks.rs | create_task handler | Add empty-title validation before the repo call |
| test/api/v1/tasks.rs | mod task_test | Add a test for empty-title rejection |
| src/db/sqlite/task.rs | TaskRepository::create | No changes; must keep accepting non-empty titles |

Column meanings:
- File: the exact path from the repo root. No abbreviations.
- Symbol/region: the function, type, impl block, or section the change touches. Use the name the codebase defines (AST-resolvable), not "around line 42".
- What changes: one sentence. Or "No changes" plus the behavior the file must keep.

Line numbers are optional hints, written in the Symbol/region cell as `(c. 42)`. Line numbers go stale; symbols do not. Never carry the change in a line number alone.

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

For bugfix tasks, in this composition:
- WHEN <trigger>, THE <system> SHALL <correct behavior>
- WHEN <trigger>, THE <system> SHALL CONTINUE TO <existing behavior>

State the bug once, in CONTEXT, with the before-and-after block. Do not add a Defect criterion that re-describes it.

## VERIFICATION
One command or step per criterion. The agent runs these to confirm done.

For feature tasks:
- <command that triggers the criterion's condition and asserts the SHALL response>

For bugfix tasks, verify in this order:
- Reproduce: <command that triggers the condition stated in CONTEXT and shows the wrong behavior before the fix>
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

1. **Name exact files and symbols.** Write `src/api/v1/tasks.rs` plus the symbol the change touches (`create_task handler`), not "the create function". Give a line number only as an optional hint. The agent must not guess locations or search for symbols.
2. **Describe what is at each symbol.** For every FILES row: what the code currently does at that symbol, and what changes (or stays the same for regression targets). The agent must not read the file to understand what's there before starting.
3. **State every convention.** Do not write "follow existing patterns". List the actual patterns: error types, test macros, response formats, naming rules, import conventions, module structure, route registration. The agent must not read neighboring files to discover conventions.
4. **Describe bugs precisely.** Do not write "fix the bug". Write: the trigger (input or state), the incorrect behavior, the expected behavior, the file:line of the defect, the root cause (why the code produces the wrong result).
5. **Include regression prevention for bugfix tasks.** For every bugfix, list the behavior that must not change. Use EARS: WHEN <trigger>, THE <system> SHALL CONTINUE TO <existing behavior>. The agent must verify no regression.
6. **Give exact verification commands.** Do not write "run the tests". Write `cargo test --lib api::v1::tasks_test`. The agent must not figure out commands.
7. **Reference the code; show the delta.** FILES points at symbols the agent reads, not at pasted copies. For every code change, add one fenced before-and-after block in CONTEXT (SKILL.md §1.10): the code as it is, then the code after the change — two `rust` blocks or one `diff` block. Prose states the reason; the block shows the change.
8. **Use EARS for criteria.** Every criterion starts with WHEN, WHILE, WHERE, IF...THEN, or no keyword (ubiquitous), followed by THE `<system>` SHALL. No exceptions.
9. **Name the system in EARS.** Use the exact component name from the codebase: `THE REST create_task handler`, `THE TaskRepository::create function`, `THE POST /api/v1/tasks endpoint`. Do not use generic names like "the system".
10. **List what is out of scope.** Scope creep is the top cause of unintended changes. State what the agent must not touch.
11. **If the spec does not fit, the task is too big.** Break it into subtasks (see [invest.md](invest.md)). Each subtask gets its own complete spec in its own `description` field.
12. **Prefer tables, code, and lists over prose.** A spec of more than ~100 lines of prose is unreadable. Move content into tables, fenced blocks, and tight lists. "Too long" means under-decomposed: split the task (see invest.md) before trimming wording.

## Worked Example — Code-Change Spec (abridged)

Real spec of the kanban duplicate-row fix, commit 977f610, abbreviated to the essential sections.

````markdown
## TL;DR
kanban_rows gave an inline subtask a second top-level card; the fix gives it no row.

## OBJECTIVE
Make kanban_rows render a subtask whose parent the column holds once, inside the parent's card.

## CONTEXT
The board shows a subtask inside its parent's card. The bug rendered it again as a standalone card, one extra card per inline subtask. The column badge and the stats did not change, which is how the duplicate went unnoticed.

kanban_rows (crates/context-frontend/src/components/task_components/kanban.rs, c. 448) filtered before it matched, so a task with no parent and a task with a held parent both took the `None` branch:

```rust
for task in tasks {
    let orphaned_parent = task
        .parent_id
        .clone()
        .filter(|parent_id| !parent_ids.contains(parent_id));
    let Some(parent_id) = orphaned_parent else {
        rows.push(KanbanRow::Parent(Box::new(task)));
        continue;
    };
```

The after code splits the two cases: no parent is a parent row, a held parent adds no row, anything else joins an orphan group:

```rust
for task in tasks {
    let Some(parent_id) = task.parent_id.clone() else {
        rows.push(KanbanRow::Parent(Box::new(task)));
        continue;
    };
    if parent_ids.contains(&parent_id) {
        continue;
    }
```

## FILES

| File | Symbol/region | What changes |
|------|---------------|--------------|
| crates/context-frontend/src/components/task_components/kanban.rs | kanban_rows (c. 448) | Split the parent-row branch from the skip branch |
| crates/context-frontend/tests/e2e/scenario_kanban.rs | kanban_inline_subtasks | Add the no-duplicate scenario |

## CRITERIA

| WHEN | THE KanbanColumn SHALL |
|------|------------------------|
| the column holds a parent and one of its subtasks | render the subtask once, inside the parent's card |
| the column holds a subtask whose parent is absent | collapse it into that parent's orphan group, one row per parent |

## VERIFICATION
- Pin the column to one parent with two subtasks: one top-level card, each subtask once below it (e2e scenario kanban_inline_subtasks).
- Run the existing kanban scenarios: all pass.
````
