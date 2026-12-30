# Types and signatures

Every value carries a type. A signature states what a command takes from the
pipeline, which parameters it needs, and what it returns. Checked on
`nu 0.117.0`.

## Type hierarchy

```text
any
├── nothing      (no output, the type of null)
├── bool
├── int
├── float
├── number       (int | float)
├── string
├── date
├── duration
├── filesize
├── binary
├── range
├── glob
├── list<T>
├── record<K, V>
├── table<T>     (list<record<T>>)
├── closure
├── block
└── error
```

The common supertype `any` accepts everything. A signature that names `any`
checks nothing, so prefer the narrowest type that fits.

## Signature forms

```nu
# parameters only
def add [a: int, b: int] { $a + $b }

# pipeline input and return type only
def count []: list -> int { $in | length }

# parameters and a pipeline type
def scale [factor: int]: list<int> -> list<int> {
  $in | each {|x| $x * $factor }
}

# no pipeline input, record output
def config []: nothing -> record { {host: "localhost", port: 8080} }

# a command that can take either form
def load []: [
  string -> record
  record -> record
  nothing -> record
] { {} }
```

The left side of the arrow is the pipeline input, the right side the return.
Without a signature the command accepts any input and returns anything.

## Pipeline input is not a parameter

`$in` and a positional parameter are different things, and a closure follows
the same rule.

```nu
# ❌ wrong: the caller must pass a list as a parameter
def my-append [list: list, value: any] {
  $list | append $value
}

# the call below fails: my-append takes no pipeline input
# my-append [1 2 3] 4
```

```nu
# ✅ right: the list arrives on the pipeline
def my-append [value: any]: list -> list {
  $in | append $value
}

print ([1 2 3] | my-append 4)     # [1, 2, 3, 4]
```

Why the difference matters: pipeline input can arrive lazily as a stream,
while every parameter is evaluated before the command body runs.

A closure takes its input either as `$in` or as a declared parameter, never
from the call site by accident:

```nu
let double = {|x| $x * 2}
print (do $double 5)          # 10
print ([1 2 3] | each $double)   # [2 4 6]
```

`do $closure arg` passes arguments; piped input reaches a closure only when
the caller pipes into a command such as `each`.

## Optional parameters and flags

```nu
def greet [
  name: string                 # required
  --loud                       # flag: bool, false when absent
  --repeat: int = 1            # named parameter with a default
  --prefix: string             # named parameter: null when absent
] {
  let message = if $loud { $name | str uppercase } else { $name }
  let tag = ($prefix | default "")
  for _ in 1..$repeat { print $"($tag)($message)" }
}

greet "Alice" --repeat 2
```

An optional positional parameter is written with a trailing `?`:

```nu
def take [required: int, optional?: string] {
  if $optional != null { print $optional }
}
```

## Complex types

```nu
def f1 [items: list<string>] { $items | length }
def f2 [matrix: list<list<int>>] { $matrix | length }
def f3 [config: record<host: string, port: int>] { $config.port }
def f4 [data: table] { $data | length }
def f5 [value: oneof<int, string>] { $value | describe }
def f6 [transform: closure] { do $transform 1 }
```

`oneof<...>` accepts any of the listed types at once: `f5 1` returns `int` and
`f5 "a"` returns `string`. A `closure` type cannot name its own input and
output types.

## Conversions

| From | To | Call |
|---|---|---|
| string | int | `"42" | into int` |
| float | int | `3.7 | into int` (truncates to 3) |
| string | float | `"3.14" | into float` |
| bool | int | `true | into int` (1) |
| int | filesize | `1024 | into filesize` |
| int | duration | `60 | into duration --unit sec` |
| string | datetime | `"2024-01-15" | into datetime` |
| string | binary | `"hello" | into binary` |

`into string` converts each element of a list, not the list as a whole:

```nu
print (42 | into string)              # "42"
print ([1 2 3] | into string)         # ["1", "2", "3"]
```

## `describe` and type guards

`describe` returns the type as a string, which is how a command branches on
input it cannot type in advance:

```nu
print (42 | describe)                 # int
print ([1 2 3] | describe)            # list<int>
print ({a: 1} | describe)             # record<a: int>

let value = 42
match ($value | describe) {
  "int" => ($value * 2)
  _ => null
}
```

A value typed `any` at the entry to a command needs the guard form:

```nu
def double-or-shout [value: any] {
  match ($value | describe) {
    "int" => ($value * 2)
    "string" => ($value | str uppercase)
    _ => null
  }
}

print (double-or-shout 21)        # 42
print (double-or-shout "ab")      # AB
```

A guard on a prefix covers the generic forms:

```nu
let value = [1 2 3]
if (($value | describe) | str starts-with "list") {
  print $"list of ($value | length)"
}
```

## Coercion

There is no implicit conversion. String interpolation is the one place a value
becomes text for free.

```nu
print $"Value: (42)"                 # Value: 42
print ("5" + (3 | into string))     # 53
print (42 == "42")                   # false: different types
```

`"5" + 3` is a parse error, not a runtime surprise. Convert explicitly when
precision matters:

```nu
let x = ("3.14" | into float)
let y = ("2.0" | into float)
print ($x + $y)
```

## Closures

A closure captures immutable variables from the scope that made it. Capture
of a `mut` variable is a parse error:

```nu
let multiplier = 10
let scale = {|x| $x * $multiplier}
print (do $scale 2)                   # 20
```

```text
# ❌ wrong: capture of mutable variable; this does not parse
mut sum = 0
[1 2 3] | each {|x| $sum = $sum + $x }
```

```nu
# ✅ right: fold with reduce
let sum = ([1 2 3] | reduce {|x, acc| $acc + $x })
print $sum                            # 6
```

`reduce` without `--fold` uses the first element as the starting accumulator;
`reduce --fold 0 {|item, acc| ...}` sets it yourself.

## Pitfalls

- `each` over a record passes the whole record as one item; use `items`,
  `values`, or `transpose` to walk the fields.
- A missing field aborts the pipeline. Use `$record.field?` and
  `default` for a field that may be absent.
- `$list | my-func a` and `my-func $list a` are different calls once a
  signature declares pipeline input.
- `str upcase`, `str downcase`, and `str collect` are gone or deprecated;
  use `str uppercase`, `str lowercase`, and `str join`.
- A signature is documentation and a runtime check: write it on every exported
  command.
