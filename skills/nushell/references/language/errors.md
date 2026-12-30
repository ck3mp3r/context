# Errors and result records

Two mechanisms, two jobs. `error make` aborts the caller and is right for a
broken invariant inside a module. A module API boundary returns a
`{status, error, data}` record instead, so the caller can branch without a
try/catch. Pick one per boundary and keep it. Checked on `nu 0.117.0`.

## `error make`

`error make` takes a record with `msg` and an optional `label`. The label
points at the source span that caused the failure.

Uncaught, this aborts the script with that message. Caught, it is data:

```nu
try {
  error make {msg: "Something went wrong"}
} catch {|err|
  print $err.msg
}
```

A label adds a span and a hint:

```nu
let value = -1
try {
  error make {
    msg: "Invalid value"
    label: {
      text: "value must be positive"
      span: (metadata $value).span
    }
  }
} catch {|err|
  print $"($err.msg) — ($err.rendered | str trim | lines | first 1)"
}
```

Put the `error make` inside a command so the span points at the caller's
argument. A caught `error make` carries `msg`, `debug`, `raw`, `rendered`, and
`details`; the label text appears in `rendered`, not as its own column. For a
failing external command the record also carries `exit_code`; see
`references/syntax/externals.md`.

## `try` and `catch`

`try` is an expression: it returns the block's value, or the `catch` block's
value when the body raised.

```nu
try {
  open missing.txt
} catch {|err|
  print $"failed: ($err.msg)"
}
```

A fallback value instead of a printed message:

```nu
let value = try { 1 + 1 } catch { null }
print $value                   # 2

let failed = try { error make {msg: "nope"} } catch { "failed" }
print $failed                  # failed
```

Nested attempts degrade gracefully, but keep the nesting shallow: a second
try inside a catch block is the last resort, not the first.

## The result record

A command that reports through data returns one shape in both outcomes:

```nu
let result = 42

# success shape
{status: "success", error: null, data: $result}

# error shape
{status: "error", error: "what went wrong", data: null}
```

Rules that keep it predictable:

- `status` is only `"success"` or `"error"`.
- `error` is always present: `null` on success, a message on failure.
- `data` carries the payload on success and `null` on failure.
- Operation-specific fields (for example `branch`, `processed`, `skipped`) are
  allowed next to the three standard ones, and set to `null` on failure.
- One message per failure, specific enough to act on.

```nu
def safe-op []: nothing -> record {
  try {
    {status: "success", error: null, data: (2 * 21)}
  } catch {|err|
    {status: "error", error: $err.msg, data: null}
  }
}

let out = (safe-op)
if $out.status == "error" {
  print $"failed: ($out.error)"
} else {
  print $"got ($out.data)"
}
```

## Validate early

Check the input before the work, and return the error record at the top of the
command:

```nu
export def "create user" [
  name: string
  email: string
]: nothing -> record {
  if $name == "" {
    return {status: "error", error: "Name cannot be empty", user: null}
  }
  if not ($email | str contains "@") {
    return {status: "error", error: "Email must contain '@'", user: null}
  }
  {status: "success", error: null, user: {name: $name, email: $email}}
}

let out = (create user "" "a@b")
print ($out | to json -r)
```

Validating after the side effect is the bug this pattern exists to stop: the
work happened, and the caller still hears "error".

## Optional access

Reading a field that may not exist aborts the pipeline. `?` turns the missing
field into `null`, and `default` replaces `null`:

```nu
let record = {a: 1}
print ($record.a?)                    # 1
print ($record.missing? | describe)  # nothing
print ($record.missing? | default "N/A")   # N/A
print ($record | default "N/A" missing)   # a: 1, missing: N/A
```

## Worked example

Validation, branch-name construction, and one branch, in the result shape:

```nu
export def "branch name from" [
  description: string
  --prefix: string
]: nothing -> record {
  if ($description | str trim) == "" {
    return {status: "error", error: "Description is required", branch: null}
  }

  let clean = ($description
    | str lowercase
    | str replace --all " " "-"
    | str replace --all --regex "[^a-z0-9-]" "")

  let branch = if ($prefix | is-not-empty) {
    $"($prefix)/feature/($clean)"
  } else {
    $"feature/($clean)"
  }

  {status: "success", error: null, branch: $branch}
}

let out = (branch name from "Add Logging" --prefix "ABC-123")
print ($out | to json -r)
```

## Pitfalls

- Mixing both mechanisms inside one command: choose `error make` or the record.
- A result record without an `error` field, or with `status: "ok"` on the
  success path.
- Validating after the work rather than before it.
- Reaching a field with a bare `$record.field` when the field can be absent.
- A `catch` block with no `|err|` binding when you need the message.
