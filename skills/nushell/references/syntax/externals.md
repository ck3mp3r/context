# External commands

An external program takes and returns text. Nushell converts at the edge: it
stringifies what it passes out and hands back lines. Every command below was
checked on `nu 0.117.0`.

## The `^` prefix and precedence

A Nushell command always wins over an external of the same name. Write `^`
when you mean the program, and you remove the guesswork for the reader.

```nu
# built-ins: Nushell's own versions
ls                     # the Nushell table, not /bin/ls
ls | find "test"        # Nushell's find: a filter over a list

# the programs
^ls -la
^find . -name "*.nu"
^git --version
```

A subexpression keeps the caret:

```nu
let files = (^ls /tmp)
let status = (^git status | lines | first 1)
```

With no built-in of that name, a bare `git status` still reaches the program.
The caret is what settles a collision, and in a script it also tells the reader
which side you meant.

## Shadowing an external with `--wrapped`

`def --wrapped` declares that your command stands in for a program. The rest
parameter collects every argument, and spreading it passes them on untouched.

```nu
def --wrapped my-git [...rest] {
  ^git ...$rest
}

my-git --version
```

Without `--wrapped`, Nushell rejects an unknown flag at parse time instead of
passing it to the program. `...rest` keeps the arguments as a list; `...$rest`
spreads them back out.

```nu
def show-args [...rest] { $rest }
show-args status porcelain          # [status, porcelain]
```

The same pattern is how a test mock shadows an external, where the body calls
`mimic call` instead of the real program; see
`references/testing/nu-mimic.md`.

## Exit codes

A failing external command raises an error. Catch it, or read `complete`.

### `complete`

`complete` never raises. It returns a record with `stdout`, `stderr`, and
`exit_code`:

```nu
let r = (^cat unknown.txt | complete)
$r.exit_code          # 1
$r.stdout             # ""
$r.stderr             # the cat error text

if $r.exit_code != 0 {
  print $"failed: ($r.stderr)"
}
```

### `try` and `catch`

The caught error record carries `exit_code` and `msg`:

```nu
try {
  ^git push
} catch {|err|
  print $"git push exited ($err.exit_code): ($err.msg)"
}
```

### `$env.LAST_EXIT_CODE`

After an external command runs, `$env.LAST_EXIT_CODE` holds its exit code, also
when the failure was caught:

```nu
try { ^sh -c "exit 5" } catch { null }
print $env.LAST_EXIT_CODE     # 5
```

Prefer `complete` when you need stdout, stderr, and the code together, and in
tests where a raised error would end the case early.

## Passing data to an external program

An external program cannot read a table. Convert first: `to text` joins a
list of strings with newlines.

```nu
# a list of strings goes out one item per line
["README.md" "main.nu"] | to text | ^grep "README"

# text straight from the external comes back as lines
^ls /tmp | lines | find "nucheck"

# the wrong form: an external cannot read structured rows
# ["README.md"] | ^grep "README"
```

`^ls | lines | find ...` filters text; `^ls | where ...` does not work because
the output is text, not rows.

## Finding a program

`which` returns an empty list when the program is missing, so it doubles as an
availability check:

```nu
which git | get path | first 1

if (which git | is-empty) {
  print "git is not on PATH"
}
```

## Pitfalls

- `find`, `ls`, `sort`, `grep`, `head`, and `tail` are not the programs of
  the same name: `find` is Nushell's list filter, and `head`/`tail` have no
  Nushell command — use `first` and `last`, or `^head` on text.
- A failing external command raises an error; a bare `^cmd; ^next` stops at the
  failure.
- `^cmd` inside a string or a quoted flag is text, not a command.
- `which git | get path` returns a list; take `first 1` for one path.
- An external that writes to stderr prints it even when its stdout is piped;
  see `references/syntax/redirection.md`.
