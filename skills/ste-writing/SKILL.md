---
name: ste-writing
description: Write unambiguous documentation and task specs using Simplified Technical English (STE). Use for technical docs, task specs, acceptance criteria, and PR descriptions.
license: GPL-2.0
metadata:
  author: ck3mp3r
  source: ASD-STE100 Issue 9 (2025), https://www.asd-ste100.org/
---

# Simplified Technical English (STE) for Documentation and Task Specs

A controlled-writing discipline derived from ASD-STE100. The goal: text that has **one interpretation**, readable by non-native speakers, translatable by machines, and actionable without guesswork.

Use this skill when writing:
- Technical documentation (procedures, descriptions, references)
- Task specs (objectives, scope, acceptance criteria, verification)
- PR descriptions, commit messages, release notes
- Any text where ambiguity causes rework or failure

## 1. Core Principles

These rules apply to **all** text you write under this skill.

### 1.1 One word = one meaning = one part of speech

Pick one word for one concept and use it **only** in that sense. Do not use the same word as different parts of speech.

| Use | Do not use |
|-----|------------|
| `test` (noun) | `test` (verb) — write "Do a test of the lights" |
| `close` (verb, "to shut") | `close` (adjective) — write "near" |
| `check` (noun) | `check` (verb) — write "Do a check" |
| `start` | `begin`, `commence`, `initiate`, `originate` |
| `make sure` | `ensure`, `verify` (unless a formal verification step) |
| `do` | `achieve`, `carry out`, `accomplish`, `perform` |
| `show` | `display`, `indicate`, `illustrate` (pick one per context) |
| `use` | `utilize`, `employ`, `leverage` |
| `about` (prep, "concerned with") | `about` (adv, "approximately") — write `approximately` |
| `end` | `finish`, `complete`, `terminate` |

**Rule:** When you choose a word for a concept, stay with that word for the entire document. Do not alternate synonyms.

### 1.2 Active voice

Write who does the action. Do not hide the actor.

| STE | Not STE |
|-----|---------|
| Install the component. | The component must be installed. |
| The system sends the data. | The data is sent by the system. |
| You must remove the cover. | The cover must be removed. |

**Exception:** Passive voice is permitted in descriptive text only when the actor is unknown or irrelevant: "During transmission, the data was corrupted."

### 1.3 Short sentences

| Text type | Max words per sentence |
|-----------|----------------------|
| Procedures (instructions) | 20 |
| Descriptions (explanations) | 25 |
| Task specs (objective, criteria) | 20 |

If a sentence exceeds the limit, split it. Each sentence carries one idea.

### 1.4 One instruction per sentence

Do not combine instructions with `and`, `then`, or semicolons.

| STE | Not STE |
|-----|---------|
| Remove the cover. Disconnect the cable. | Remove the cover and disconnect the cable. |
| Set the switch to ON. Wait 5 seconds. | Set the switch to ON, then wait 5 seconds. |

### 1.5 Articles required

Use `the`, `a`, or `an` before nouns. Omit articles only in:
- Titles and headings
- Lists of items after a colon
- Variable names and code identifiers

| STE | Not STE |
|-----|---------|
| Install the pump. | Install pump. |
| Examine the seal for damage. | Examine seal for damage. |

### 1.6 One topic per paragraph

- Each paragraph covers exactly one topic.
- Maximum **6 sentences** per paragraph.

- Separate one topic from the next with a blank line. Never weld paragraphs, bullet lists, or headings into one clump of text.
- Each item of a vertical list: one per line. A semicolon does not justify putting two items on one line.
- Between two consecutive bullet lists: one short paragraph (max 2-3 sentences) or a blank line plus a lead-in sentence. A page of back-to-back bullet walls is not paragraphed text.
- Headings carry one blank line before and after them.
- Use vertical lists for three or more related items.

### 1.7 Conditional clauses first

Put conditions the reader must know **before** they act at the **start** of the sentence, not the end.

| STE | Not STE |
|-----|---------|
| If the temperature is more than 80°C, stop the engine. | Stop the engine if the temperature is more than 80°C. |
| Before you open the valve, make sure the pressure is zero. | Make sure the pressure is zero before you open the valve. |

### 1.8 No past tense in procedures

Procedures use the **imperative** (command) form. Do not use past tense for steps.

| STE | Not STE |
|-----|---------|
| Remove the bolt. | Removed the bolt. |
| Install the cover. | The cover was installed. |

Descriptions may use simple present, simple past, or past participle (as adjective only): "The damaged wire caused the failure."

### 1.9 Simple words over complex

Prefer the most common word that conveys the meaning exactly. See §4 for the approved word list.

### 1.10 Code blocks, not inline backticks

Use a fenced code block with a language tag for any multi-line code, shell command, command output, JSON, or config. A fence preserves line breaks and indentation. An inline backtick collapses them.

| STE | Not STE |
|-----|---------|
| A fenced `bash` block for a command and its output. | `curl -i http://localhost:8080/health` inline, where line breaks are lost. |

For a command with output, write one fenced block:

````markdown
Run the health check:

```bash
curl -i http://localhost:8080/health
```
````

- A language tag is required: `bash`, `json`, `yaml`, `rust`, `nu`, `markdown`, or `text`.
- One fence per concern. A command, its output, and the explanation are separate blocks, not one wall of text.
- Inline backticks are only for identifiers, file paths, or short literal values inside a sentence.
- A code change always shows a before-and-after block: two fenced `rust` blocks, or one fenced `diff` block, under the file or section that names the change. Never describe a code change as prose ("restructure the match on task.parent_id"). Prose states the reason; the block shows the change.

### 1.11 No AI drifts

Do not drift from the plain statement. These patterns appear in generated text. Each one removes information or hides the actor.

| Drift | Not STE | STE |
|-------|---------|-----|
| Inflated significance | "This crucial fix is a testament to the team." | "This fix removes the duplicate row." |
| "not just X, it is Y" reframe | "It is not just a cache, it is a performance layer." | "It is a cache. It holds the last 100 keys." |
| Decorative triplet | "fast, reliable, and scalable" | State one property with its number: "replies in less than 500 ms" |
| Vague attribution | "Studies show that specs fail without code." | Name the source, or delete the claim. |
| Filler aside | "It is important to note that the column renders twice." | "The column renders twice." |

Write the claim and its evidence, or delete the claim. If a sentence survives the loss of every adjective, keep it. Otherwise rewrite it.

### 1.12 Plain formatting

Format carries no meaning; structure does.

- No bold as emphasis. Bold marks only labels, defined terms, and table headers.
- No emoji, in any document produced under this skill.
- A heading is followed by at most two sentences of unbroken prose. A longer section becomes a list, a table, or a subheading.
- A vertical list needs three or more items. Two related items are one sentence. Five aligned fields are a table.

## 2. Documentation Rules

Apply these when writing technical docs, README sections, API docs, or runbooks.

### 2.1 Procedures vs. descriptions

| Aspect | Procedures (steps) | Descriptions (explanations) |
|--------|---------------------|----------------------------|
| Voice | Active, imperative | Active preferred; passive if actor unknown |
| Tense | Imperative only | Present, past, past participle (adj.) |
| Sentence max | 20 words | 25 words |
| Structure | Numbered steps | Paragraphs, one topic each |
| Articles | Required | Required |

### 2.2 Warning and caution structure

Safety-critical notes start with a **clear command or condition**, not an explanation.

```
WARNING: If hot oil touches your skin, injuries can occur.
         Make sure the system is depressurized before you open the valve.

CAUTION: Do not use a wrench on the plastic nut. Damage to the nut can occur.
```

### 2.3 Step structure

```
1. Remove the two bolts that hold the cover.
2. Lift the cover from the housing.
3. Examine the gasket for damage.
   - If the gasket is damaged, install a new gasket.
   - If the gasket is not damaged, install the gasket again.
```

Each step: one action, one sentence. Sub-steps for conditional branches.

## 3. Task Spec Writing

A developer-ready task is one whose `title` and `description` give a developer agent everything it needs to start coding immediately. The spec author does the research; the developer agent does the implementation.

Write the spec in the task `description` field using the TL;DR → OBJECTIVE → CONTEXT → FILES → PATTERNS → SCOPE → CRITERIA → VERIFICATION structure. The full detail lives in the reference files:

- [references/spec-structure.md](references/spec-structure.md) — section anatomy, field placement (title/description/note/parent/subtask), whitespace rulings, and the 12 spec rules.
- [references/ears.md](references/ears.md) — EARS notation for acceptance criteria (WHEN/WHILE/WHERE/IF...THEN).
- [references/invest.md](references/invest.md) — INVEST decomposition, when to break a task into subtasks, and how.
- [references/quality.md](references/quality.md) — requirements smells and banned words, the quality checklist, and task-set refinement.

The prose rules above (§1, §2) apply to every part of the spec: active voice, short sentences, one word = one meaning, fenced code blocks.

## 4. Controlled Vocabulary Quick Reference

A compact list of approved words and their single meanings. This is **not** the full STE dictionary (~900 words) — it covers the words most likely to cause ambiguity in software documentation and task specs.

### Verbs — approved forms

Use only these forms: infinitive, imperative, simple present, simple past, past participle (as adjective). No `-ing` forms except as nouns or adjectives.

| Word | Approved meaning | Do not use for |
|------|-----------------|----------------|
| `add` | To put something in | `insert`, `append`, `attach` (choose one) |
| `adjust` | To change to a specified value | `tune`, `calibrate` (unless precise) |
| `change` | To make different | `modify`, `alter`, `update` (pick one per doc) |
| `check` | Noun only: "do a check" | `check` as verb — use `examine` or `do a check` |
| `close` | To shut (door, valve, circuit) | `close` as adjective — use `near` |
| `connect` | To join physically or logically | `attach`, `link`, `couple` (pick one) |
| `decrease` | To make less | `reduce`, `lower`, `diminish` |
| `do` | To perform an action | `execute`, `perform`, `accomplish`, `carry out` |
| `examine` | To look at carefully | `inspect`, `review`, `analyze` (unless specific) |
| `find` | To locate | `detect`, `discover`, `identify` |
| `install` | To put in position for use | `mount`, `place`, `set up` (pick one) |
| `make sure` | To confirm | `ensure`, `verify` (unless formal verification) |
| `remove` | To take out | `delete` (for data), `detach`, `extract` (pick one) |
| `replace` | To put a new item in place of an old one | `substitute`, `swap` |
| `set` | To adjust to a value | `configure` (unless config files) |
| `show` | To display or present | `demonstrate`, `indicate`, `illustrate` |
| `start` | To begin operation | `begin`, `commence`, `initiate`, `launch` |
| `stop` | To end operation | `halt`, `terminate`, `cease` |
| `test` | Noun only: "do a test" | `test` as verb — use `do a test` |
| `use` | To employ for a purpose | `utilize`, `employ`, `leverage` |

### Quantity and comparison

| Word | Approved meaning | Do not use |
|------|-----------------|-----------|
| `more` | Greater in amount | `greater`, `higher`, `larger` (pick one per doc) |
| `less` | Smaller in amount | `fewer` (for countable — but pick one per doc) |
| `about` | Concerned with (prep) | `approximately` — use `approximately` for "roughly" |
| `near` | Close to (prep/adj) | `close`, `adjacent` |
| `before` | Earlier in time or order | `prior to`, `ahead of` |
| `after` | Later in time or order | `following`, `subsequent to` |

## 5. Self-Review Checklist

Run this checklist against your text before you finish. Each item is a yes/no question. If any answer is "no", revise.

### Vocabulary
- [ ] Each word has one meaning in this document.
- [ ] No synonyms alternate for the same concept.
- [ ] No banned words from the §3.5 list (in task specs).
- [ ] Approved verb forms only (no `-ing` as verb, no past tense in procedures).

### Sentences
- [ ] Procedures: each sentence ≤ 20 words.
- [ ] Descriptions: each sentence ≤ 25 words.
- [ ] One instruction per sentence.
- [ ] Articles present before nouns (unless title, list, or identifier).
- [ ] Conditional clauses come before the instruction they affect.

### Structure
- [ ] One topic per paragraph.
- [ ] Max 6 sentences per paragraph.
- [ ] Warnings and cautions start with a command or condition.
- [ ] Numbered steps for procedures; paragraphs for descriptions.

### Voice and tense
- [ ] Active voice in procedures (named actor, imperative).
- [ ] No past tense in procedures.
- [ ] Passive voice only in descriptions when the actor is unknown.

### Task specs only
- [ ] Objective is one sentence, max 20 words.
- [ ] TL;DR opens the spec: one sentence, max 20 words.
- [ ] Scope lists what is included AND excluded.
- [ ] Each acceptance criterion is testable (true/false after the task).
- [ ] Each criterion has a corresponding verification step.
- [ ] No `should`, `may`, `appropriate`, `reasonable`, `correct`, `as needed`, `if necessary`, `etc.`.

## 6. Before and After Examples

### Example A — Procedure

**Before (not STE):**
> The component should be removed from the housing and then inspected for any damage that might be visible. If damage is found, a replacement should be installed.

**After (STE):**
> 1. Remove the component from the housing.
> 2. Examine the component for damage.
> 3. If the component is damaged, install a new component.

Why: Active voice, imperative, one instruction per sentence, conditional clause first, no `should`, no `might be visible` (vague).

### Example B — Task spec objective

**Before (not STE):**
> Implement a health check endpoint.

**After (STE):**
> OBJECTIVE: Add a `GET /health` endpoint to the API that returns HTTP 200 when the database is reachable and HTTP 503 when the database is not reachable.

Why: Names the actor (implicit "you"), the action (`add`), and the exact result (status codes by condition). Testable.

### Example C — Acceptance criteria

**Before (not STE):**
> - Endpoint should return appropriate status codes.
> - Handle errors gracefully.
> - Make sure it's performant.
> - etc.

**After (STE):**
> CRITERIA:
> - A `GET /health` request returns HTTP 200 when the database is reachable.
> - A `GET /health` request returns HTTP 503 when the database is not reachable.
> - The response body is `{"status": "ok"}` for HTTP 200.
> - The response body is `{"status": "down"}` for HTTP 503.
> - The endpoint responds in less than 500 milliseconds.
>
> VERIFICATION:
> - With the database running, `curl -i http://localhost:8080/health` returns 200 and body `{"status": "ok"}`.
> - With the database stopped, `curl -i http://localhost:8080/health` returns 503 and body `{"status": "down"}`.
> - The response time is less than 500 milliseconds (measure with `curl -w "%{time_total}"`).

Why: Each criterion is binary. No `appropriate`, `gracefully`, `performant`, `etc.`. Each has a verification step with a concrete command and expected result.

### Example D — PR description

**Before (not STE):**
> This PR makes some improvements to the caching layer and fixes a few bugs. The cache should be more reliable now.

**After (STE):**
> ## Summary
> Replace the in-memory cache with a Redis backend so that cache data survives process restarts.
>
> ## Changes
> - Remove the in-memory hashmap cache.
> - Add a Redis client (`redis-rs` 0.24).
> - Move the cache module from `cache/memory.rs` to `cache/redis.rs`.
>
> ## Criteria
> - After a process restart, the cache contains the data that was set before the restart.
> - A `GET cache:key` command in Redis returns the value that the API set.
>
> ## Verification
> - Set a key through the API. Restart the process. Get the key through the API. The value is the same.
> - Run `redis-cli GET cache:test_key`. The value matches the value set by the API.

Why: No `improvements` (vague), no `a few bugs` (unspecified), no `should be more reliable` (untestable). Each change is a single action. Each criterion is binary. Each verification names the action and expected result.

## 7. Adapting STE for Software

STE was designed for hardware maintenance. These adaptations apply it to software documentation and specs without losing its discipline.

| STE hardware concept | Software adaptation |
|---------------------|---------------------|
| Component, valve, bolt | Module, function, endpoint, config key |
| Examine for damage | Run test; inspect output, logs, metrics |
| Install / remove | Add / delete (code, files, config) |
| Make sure pressure is zero | Make sure the database is stopped |
| Warning: hot oil | Warning: this command deletes production data |
| Torque spec: 40 Nm | Threshold: response time < 500 ms |

Keep the **rules** (one meaning, active voice, short sentences, testable criteria). Adapt the **vocabulary** to your domain. If you introduce a domain word (e.g., `deploy`, `rollback`), define it once in the document and use it consistently.

## 8. When Not to Use This Skill

Do **not** load this skill for:
- Creative writing, marketing copy, or conversational responses.
- Code comments (follow the codebase's comment style instead). Fenced code blocks in documentation are in scope — see §1.10.
- Oral communication or chat messages.

## 9. Pressure-Testing This Skill

A rule earns its place only when it changes output. Give each rule this pressure test:

1. Write a pass-criteria checklist for the rule. One checkbox per criterion, each binary.
2. Produce one sample without the skill (baseline) and one with the skill.
3. Score both samples against every criterion.
4. Keep a criterion when the baseline fails it and the skilled sample passes it. Drop a criterion both samples pass; it adds words, not control.
5. Record the scores next to the rule.

Score line format:

- [ ] <criterion> — baseline: fail/pass; with skill: pass

Criterion that survives the test:

| Criterion | Baseline | With skill |
|-----------|----------|------------|
| States the trigger before the behavior | fail | pass |
| Names the exact file and symbol | fail | pass |