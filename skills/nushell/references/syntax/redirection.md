# Redirection and command chaining

A redirect binds to the pipeline it sits in. Nushell streams carry typed
values, so `out>`, `err>`, and `o+e>` move the same data a pipeline moves.
Behaviour below was checked on `nu 0.117.0`.

## Bash to Nushell stream names

| Bash or zsh | Nushell | What it does |
|---|---|---|
| `cmd 2>&1` | `cmd o+e>\|` | send stdout and stderr into the pipeline |
| `cmd > file 2>&1` | `cmd o+e> file` | write both streams to one file |
| `cmd 2> /dev/null` | `cmd e> /dev/null` | drop stderr |
| `cmd > /dev/null 2>&1` | `cmd o+e>\| ignore` | discard both streams |
| `cmd > out.log 2> err.log` | `cmd out> out.log err> err.log` | one file per stream |
| `cmd \| tail -20` | `cmd \| last 20` | last 20 items |
| `cmd \| head -10` | `cmd \| first 10` | first 10 items |
| `cmd \| grep pat` | `cmd \| lines \| ^grep pat` | filter external text |
| `export VAR=val` | `$env.VAR = "val"` | set an environment variable |
| `echo $VAR` | `$env.VAR` | read an environment variable |
| `unset VAR` | `hide-env VAR` | remove an environment variable |

## Operators

```nu
# stdout only
^sh -c "echo out; echo err 1>&2" out> out.log      # long form
^sh -c "echo out" o> out.log                        # short form
^sh -c "echo out" | lines                           # stdout to the pipeline

# stderr only
^sh -c "echo out; echo err 1>&2" err> err.log
^sh -c "echo out; echo err 1>&2" e> err.log
^sh -c "echo out; echo err 1>&2" err>| lines

# both streams
^sh -c "echo out; echo err 1>&2" out+err> all.log
^sh -c "echo out; echo err 1>&2" o+e> all.log
^sh -c "echo out; echo err 1>&2" out+err>| lines
^sh -c "echo out; echo err 1>&2" o+e>| lines
```

`o+e>| lines` on the command above returns two rows: the stdout line first,
then the stderr line.

Stdout has no pipe redirect: `out>|` and `o>|` fail to parse, because piping
stdout is plain `|`. Only `err>|`, `e>|`, `out+err>|`, and `o+e>|` exist.

## Discarding output: `o+e>| ignore` is not `| ignore`

`cmd o+e>| ignore` discards both streams of an external command, while
`cmd | ignore` discards only the pipeline value and lets the command's stderr
reach the terminal. Pick by what you want gone.

```nu
# stderr still prints to the terminal
^sh -c "echo out; echo err 1>&2" | ignore

# nothing prints
^sh -c "echo out; echo err 1>&2" o+e>| ignore

# a bare value is discarded the same way
[1 2 3] | ignore
```

## Chaining commands

Nushell has no `&&` and no `||`. Use `;` to run the next command, and
`try { ... } catch { ... }` for a fallback.

```bash
# bash: does not parse in Nushell
cmd1 && cmd2
cmd1 || cmd2
```

```nu
# sequential: the second command runs even if the first failed
^sh -c "true"; ^sh -c "echo done"

# run the next command only when the first succeeds
try { ^sh -c "true" } catch { null }
^sh -c "echo done"

# fallback on failure
try { ^sh -c "exit 1" } catch { ^sh -c "echo fallback" }
```

A failing external command raises an error, so in a script the `;` form stops
at the failure unless you catch it.

## Redirect scope

A redirect covers the pipeline it is attached to, no more.

```nu
# one redirect per pipeline: both commands write to the file
^sh -c "echo one" o+e> all.log
^sh -c "echo two" o+e> all.log
```

A parenthesised block returns its last value, so redirecting the block writes
that value only:

```nu
("one"; "two") o> out.txt     # out.txt holds "two"
```

## Cross-platform null device

The `std` library resolves the null device for you:

```nu
use std
^sh -c "echo out" e> (std null-device)
```

## Pitfalls

- `2>&1`, `> file 2>&1`, `2> /dev/null`, and `&&` are bash syntax and fail to
  parse in Nushell.
- `| ignore` after an external keeps its stderr; use `o+e>| ignore`.
- `str collect` no longer exists; join text with `str join ""` or `lines`.
- A block in parentheses returns one value, not the output of each command in
  it.
