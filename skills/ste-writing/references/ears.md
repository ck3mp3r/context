# EARS Notation for Acceptance Criteria

Write each acceptance criterion using one of the five EARS patterns. The keyword comes first, then the system name, then `SHALL` and the response. This fixed clause order makes every criterion directly testable — the condition is the test trigger, the response is the expected result.

| Pattern | Keyword | Template | When to use |
|---------|---------|----------|-------------|
| Ubiquitous | (none) | THE `<system>` SHALL `<response>` | Always-true behavior, no trigger |
| Event-driven | **WHEN** | WHEN `<trigger>`, THE `<system>` SHALL `<response>` | Something happens, system responds |
| State-driven | **WHILE** | WHILE `<state>`, THE `<system>` SHALL `<response>` | Behavior active during a condition |
| Optional feature | **WHERE** | WHERE `<feature>`, THE `<system>` SHALL `<response>` | Only if a feature/variant exists |
| Unwanted | **IF...THEN** | IF `<error condition>`, THEN THE `<system>` SHALL `<response>` | Error, fault, or failure handling |

Combine patterns for complex behavior: WHILE `<state>`, WHEN `<trigger>`, THE `<system>` SHALL `<response>`.

Examples:

```
WHEN a POST /api/v1/tasks request has an empty title, THEN THE API SHALL return HTTP 422 with a DbError::Validation message containing "title".

WHEN a POST /api/v1/tasks request has a valid body, THE API SHALL return HTTP 201 with the created task in the response body.

WHILE the database is unreachable, THE API SHALL return HTTP 503 for all task endpoints.

THE TaskRepository::create function SHALL persist the task with the exact field values from the input.
```

Each criterion maps to one verification: the trigger/state/condition is how you set up the test, the SHALL clause is what you assert.
