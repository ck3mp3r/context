# Running Nushell tests

## Manual verification

When a task asks for manual verification, run the command by hand, observe the
result, and report it. Do not script around it:

- Do not write Nushell scripts that drive the program under test with
  `job spawn`, `job send`, or `job kill` to automate an interactive session.
- Do not spawn the binary in a PTY from a shell script and poll for its exit.
- Do not invent automation that the task did not ask for.

A behaviour you cannot check by hand gets flagged, not automated. The script
that fakes an interactive session passes whether or not the feature works.

## Test discovery

A test is an exported command whose name starts with `test `:

```nu
export def --env "test git status is clean" [] {
  assert equal 1 1
}
```

The name is a quoted string, never an identifier, and the `test ` prefix is what
a runner looks for. In a fresh `nu` process:

```nu
scope commands
  | where type == "custom"
  | where name starts-with "test "
  | get name
```

## One process per test

Run each test in its own `nu --no-config-file` process. Every test then starts
with an empty mock registry and clean environment state, and a failing test
leaves nothing behind for the next one.

```text
nu --no-config-file -c 'source tests/test_git.nu; test git status is clean'
```

`--no-config-file` is the standard invocation for tests and for scripts that
must be reproducible: the user's `config.nu` and `env.nu` do not load, so
aliases, prompt settings, and their `$env` edits cannot change the outcome.

A single test file also runs directly, since it only defines commands and
calls nothing on its own:

```text
nu --no-config-file tests/test_git.nu
```

## A runner

Discovery plus one process per test, with the count and the exit code the gate
needs:

```nu
def main [] {
  let results = (
    glob tests/**/test_*.nu | each {|file|
      let names = (
        nu --no-config-file -c $"source ($file); scope commands | where type == 'custom' | where name starts-with 'test ' | get name | to json -r"
        | from json
      )
      $names | each {|name|
        let run = (nu --no-config-file -c $"source ($file); ($name)" | complete)
        if $run.exit_code == 0 {
          {test: $name, status: "pass"}
        } else {
          {test: $name, status: "fail", error: ($run.stderr | lines | first 1)}
        }
      }
    } | flatten
  )
  $results | where status == "fail" | each {|r| print $"FAIL ($r.test): ($r.error)" }
  let passed = ($results | where status == "pass" | length)
  print $"($passed)/($results | length) passed"
  if ($results | where status == "fail" | is-not-empty) { exit 1 }
}
```

Reading the child through `complete` keeps its stderr in the report. A bare
`nu -c` in a `try` block gives only "External command had a non-zero exit
code".

## The `MOCK_*` environment pattern is outdated

The `MOCK_<command>_<args>` environment-variable pattern is outdated: it needs
a hand-written wrapper per program, encodes arguments in a variable name, and
cannot express call counts. nu-mimic replaces it. See
`references/testing/nu-mimic.md`.

## Pitfalls

- A test that needs `--env` on the function is a test that writes to `$env`;
  without the flag the write disappears.
- An unexported `def "test ..."` is invisible to the runner.
- Running the whole suite in one process leaks the mock registry from test to
  test.
- A test that shells out to a real `nu` process is slow and flaky; mock the
  boundary instead (see `references/testing/cross-language.md`).
