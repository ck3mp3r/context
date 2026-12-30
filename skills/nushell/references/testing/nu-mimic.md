# Mocking external commands with nu-mimic

nu-mimic replaces an external command in a test with a registered answer. The
test states which calls it expects, and the framework fails the test when the
call does not arrive. Import the framework into the test file (`use my-mimic *`
plus the `std/assert` commands you need) before anything else.

Every block below assumes that import: in a project without nu-mimic the
`with-mimic` and `mimic` calls are unknown commands and the block fails at
runtime.

## The `with-mimic` pattern

Prefer `with-mimic`. It calls `mimic reset` before the body and `mimic verify`
after it, so a failing assertion still verifies the calls.

```nu
export def --env "test git status is clean" [] {
  with-mimic {
    mimic register git {args: [status], returns: ""}

    def --env --wrapped git [...args] { mimic call git $args }

    let result = (git status)
    assert equal "" $result
  }
}
```

## The manual pattern

Use the manual form when the test verifies calls in the middle, or runs several
phases. Module tests that share one file of wrapped commands use this form: the
wrapper file is imported **before** the module under test, and each test calls
`mimic reset` and `mimic verify` itself.

```nu
export def --env "test git status is clean" [] {
  mimic reset

  mimic register git {args: [status], returns: ""}

  def --env --wrapped git [...args] { mimic call git $args }

  let result = (git status)
  assert equal "" $result

  mimic verify
}
```

Keeping the wrappers in one file and importing that file first saves repeating
the `--wrapped` definitions in every test.

## The register spec

| Field | Meaning |
|---|---|
| `args` | the argument matcher (see below) |
| `returns` | the value the call returns |
| `times` | how many calls the test expects; `mimic verify` fails on a mismatch |
| `exit_code` | non-zero makes the call raise an error whose message is `returns` |

```nu
mimic register git {
  args: [status, --porcelain]
  returns: "M file.txt"
  times: 1
}
```

## Matchers

| Matcher | Example | Matches |
|---|---|---|
| exact | `args: [status, --porcelain]` | that exact argument list |
| wildcard | `args: [status, _]` | one argument in that position |
| any | `args: "any"` | every call of the command |
| regex | `args: {type: "regex", pattern: "status.*porcelain"}` | the joined arguments |
| contains | `args: {type: "contains", value: "--verbose"}` | that value anywhere in the list |

```nu
mimic register git {args: [status, _], returns: "clean"}
mimic register git {args: "any", returns: "default"}
mimic register git {
  args: {type: "regex", pattern: "log.*oneline"}
  returns: "abc123 a commit"
}
mimic register gh {
  args: {type: "contains", value: "--json"}
  returns: "[]"
}
```

Prefer the exact or wildcard matcher: an `"any"` registration passes the test
even when the command is called with the wrong arguments.

## `times` and consumption

`times: N` expects exactly N matching calls. `times: 1` is also *consumed*: once
it is used, later calls fall through to the next matching registration.

```nu
with-mimic {
  mimic register git {args: [fetch], times: 1, returns: "fetching"}
  mimic register git {args: [fetch], returns: "up to date"}

  def --env --wrapped git [...args] { mimic call git $args }

  git fetch      # "fetching"; the first registration is now consumed
  git fetch      # "up to date"
}
```

That is how a test simulates a change of state between two identical calls.

## Simulating a failure

A non-zero `exit_code` makes `mimic call` raise, and `returns` becomes the error
message:

```nu
with-mimic {
  mimic register git {
    args: [push]
    exit_code: 1
    returns: "remote rejected"
  }

  def --env --wrapped git [...args] { mimic call git $args }

  let outcome = try { git push; "ok" } catch { "failed" }
  assert equal "failed" $outcome
}
```

## `--env` and `--wrapped`

Both flags are required, for different reasons:

- `--env` keeps the registry write. A function without it drops every change to
  `$env` when it returns, so the registration disappears.
- `--wrapped` lets the command shadow an external program and accept its flags.
- `...args` captures every argument; the mock needs the whole list.

```nu
# correct
def --env --wrapped git [...args] { mimic call git $args }
```

```text
# wrong: the registry write is lost
def git [...args] { mimic call git $args }
```

## Assertions

```nu
let result = {status: "success", error: null}
let expected = "clean"
let actual = "clean"

assert equal $expected $actual                              # equality
assert (($result | describe) | str starts-with "record")   # type check
assert ("error" in ($result | columns))                     # field present

if $actual != $expected {
  error make {msg: $"expected ($expected), got ($actual)"}
}
```

## Pitfalls

- A missing `--env` silently drops the registration, and the test then fails on
  a real command call.
- A missing `--wrapped` turns the wrapper into a plain command that rejects the
  program's flags.
- A matcher that is looser than the call hides a wrong argument list.
- `times` is a count, not a minimum; `times: 3` fails on two calls and on four.
- `mimic verify` belongs to the framework: with `with-mimic` you do not call it
  yourself, and with the manual pattern you must.
- A wrapper imported after the module under test does not shadow anything.
