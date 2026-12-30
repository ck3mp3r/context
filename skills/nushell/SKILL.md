---
name: nushell
description: Nushell scripting and testing — always-on laws plus routes into reference files for shell syntax, the language, and tests. Use when writing or reviewing a Nushell script or module, translating bash or zsh to Nushell, calling an external command, handling Nushell errors, building a `def main` CLI, or mocking an external command in a Nushell test.
metadata:
  author: ck3mp3r
  version_target: "0.100+"
---

# Nushell

Nushell treats every value as typed data, not text. A pipeline carries a table
or a record, and a command that shares a name with a bash tool behaves
differently. Minimum version for this skill: `nu 0.100+`.

## How to use this skill

- Read the laws first. They hold for every Nushell file you write or review.
- Find the work in the router table, then open only the reference file it names.
- A reference file holds rules and gotchas, not a tutorial. Run its `nu` blocks
  before you rely on a behaviour.

## Laws

1. Nushell-only syntax: `;` not `&&`, `try { a } catch { b }` not `||`, `cmd o+e>|` not `2>&1`.
2. Prefix an external with `^` when its name collides with a built-in: `^find . -name "*.nu"`.
3. Read an external's exit code from `complete`: `let r = (^git push | complete); $r.exit_code`.
4. Reach an uncertain field with `?` and `default`: `$record.field? | default "N/A"`.
5. A mock that shadows an external is both `--env` and `--wrapped`: `def --env --wrapped git [...args] { mimic call 'git' $args }`.
6. Declare a type signature on every exported command: `export def "process file" [path: string]: nothing -> record`.
7. Errors stay split: `error make` aborts inside a module; a module API boundary returns a `{status, error, data}` record.
8. Mock with nu-mimic; run tests under `--no-config-file`: `nu --no-config-file tests/test_feature.nu`.

## Router

| Task | Read |
|---|---|
| Redirect or discard a stream, chain two commands, scope a redirect | references/syntax/redirection.md |
| Call an external, shadow one, read its exit code, feed it data | references/syntax/externals.md |
| Read, set, or hide an environment variable, PATH edits, `def --env` | references/syntax/environment.md |
| Type hierarchy, parameter and pipeline signatures, conversions, `$in` | references/language/types.md |
| Row conditions vs closures, lazy vs eager, `each --flatten`, `par-each` | references/language/pipelines.md |
| `error make`, try/catch, `{status, error, data}` result records | references/language/errors.md |
| `def main` subcommands, shebang tools, directory modules with `mod.nu` | references/language/modules-cli.md |
| Mock an external command: `with-mimic`, matchers, `times`, `exit_code` | references/testing/nu-mimic.md |
| Discover and run tests, manual verification, `--no-config-file` | references/testing/running.md |
| Test Nushell from Rust: `CommandExecutor`, the `nu` availability skip | references/testing/cross-language.md |

## Checks

Run the syntax guard on every `.nu` file you touch. It prints JSON diagnostics
on stdout and still exits 0, so read the diagnostics, not the exit code:

```text
nu --ide-check 100 my_script.nu
```

Run a script, or a whole test file, without the user's configuration:

```text
nu --no-config-file tests/test_feature.nu
```

## Version notes

- `nu 0.100+` is the minimum this skill assumes.
- Command details still move between releases: `filter` is gone (use `where`),
  `each` grew `--flatten` and `--keep-empty`, and `complete` returns a record of
  stdout, stderr, and exit code. When a block in a reference file does not match
  the `nu` you run, check the command help before copying it.
- A reference file names the release when one behaviour is version-sensitive.
  Every other statement describes `0.100+`.
