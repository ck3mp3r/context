# Environment variables

`$env.NAME` is the variable, not `$NAME`. A function that assigns to `$env`
keeps the change only when it is declared `--env`. Behaviour checked on
`nu 0.117.0`.

## Set, read, hide

```nu
# set in the current scope
$env.FOO = "BAR"

# read
print $env.HOME

# read without failing when the variable is missing
print ($env.OPTIONAL_VAR? | default "unset")

# remove
hide-env FOO
print $env.FOO?          # null
```

`unset VAR` and `export VAR=value` are shell syntax and fail to parse.

Test for presence by asking for the column list:

```nu
if "HOME" in ($env | columns) {
  print "HOME is set"
}
```

## Scoped values

One command with one extra variable:

```nu
FOO=BAZ ^sh -c 'echo $FOO'      # BAZ
```

A block with extra variables. The change ends with the block:

```nu
with-env {FOO: "BAR"} {
  print $env.FOO                # BAR
}
print $env.FOO?                 # null again
```

## PATH

`$env.PATH` is a `list<string>` on `nu 0.117.0`, also under
`--no-config-file`, so edit it with list commands:

```nu
$env.PATH = ($env.PATH | prepend "/usr/local/bin")    # highest priority
$env.PATH = ($env.PATH | append "/opt/bin")          # lowest priority
$env.PATH = ($env.PATH | where $it != "/unwanted/path")
```

The older `split row (char esep)` form describes a string `PATH` and fails on
a list. This is version-sensitive: state the `nu` version when you rely on the
list form.

## Scope: `def --env` and `do --env`

A plain `def` loses an environment assignment when it returns. Mark the
command `--env` to keep it:

```nu
# the assignment is discarded at the end of the call
def set-plain [] { $env.PLAIN = "x" }
set-plain
print $env.PLAIN?              # null

# the assignment stays
def --env set-env [] { $env.PERSIST = "y" }
set-env
print $env.PERSIST?            # y
```

The same rule applies to blocks:

```nu
do { $env.SCOPED = "s" }
print $env.SCOPED?             # null

do --env { $env.LEAKY = "t" }
print $env.LEAKY?              # t
```

This is the flag a test mock needs: writing to the mock registry inside a
function without `--env` drops the write. See
`references/testing/nu-mimic.md`.

## Loading several variables at once

`load-env` takes a record:

```nu
load-env {API_KEY: "secret", REGION: "eu"}
print $env.REGION
```

## Pitfalls

- `$VAR` is a Nushell variable, not an environment variable; use `$env.VAR`.
- A `def` without `--env` silently drops every `$env` assignment it makes.
- `$env.PATH` is a list; `prepend`, `append`, and `where` work on it.
- `hide-env` removes a variable for the current scope only.
