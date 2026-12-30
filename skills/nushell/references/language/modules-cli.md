# Modules and `def main` CLIs

A command name with spaces is a subcommand. Depth is the number of words. One
file holds a small tool; a directory module holds a large one. Checked on
`nu 0.117.0`.

## `def main` and subcommands

```nu
def main [] {
  help main
}

def "main create" [name: string] {
  print $"created ($name)"
}

def "main list" [] {
  print "listed"
}
```

Run as a script, `nu tool.nu` calls `main`, and the extra words select the
subcommand:

```text
nu tool.nu            # runs main, prints help
nu tool.nu create foo # runs "main create"
nu tool.nu list       # runs "main list"
```

Inside a script that imported the module, the same call is written as bare
words:

```text
main create foo
```

Quoting the name does not work at the call site: `("main create" foo)` is a
parse error. The quotes belong to the definition only.

## Depth is spaces

One more word, one more level:

```nu
def main [] { help main }

def "main repo" [] { help main repo }

def "main repo create" [name: string] { print $"init ($name)" }

def "main repo clone" [url: string] { print $"clone ($url)" }
```

`nu tool.nu repo` prints the help of the middle level; `nu tool.nu repo create
foo` reaches the leaf.

## The name prefix rule

`main` is a convention, not a keyword. Whatever name the entry command has
becomes the prefix for every subcommand:

```nu
def mytool [] { help mytool }

def "mytool create" [name: string] { print $"created ($name)" }
```

`nu mytool.nu create foo` calls `"mytool create"`. Pick one name and use it for
every command in the tool.

## Shebang executables

Add a shebang and the script becomes the entry point itself:

```nu
#!/usr/bin/env nu

def main [] {
  help main
}

def "main list" [] {
  print "listed"
}
```

After `chmod +x tool.nu`, `./tool.nu list` runs `"main list"` with no `nu` in
front. The subcommand prefix stays `main`.

## Namespace stubs

A level with no arguments of its own becomes a stub that prints its help:

```nu
def "main config" [] {
  help main config
}
```

Stubs give every level a `--help` target and keep the shape of the tree
visible.

## Directory modules

When the tool grows past one file, split it into a directory with a `mod.nu`
entry point.

```text
mytool/
├── mod.nu
├── database.nu
└── server.nu
```

`mod.nu` is required: without it Nushell does not treat the directory as a
module. It declares the entry and re-exports every sibling file:

```text
# mod.nu
export def main [] {
  help main
}

export use ./database.nu *
export use ./server.nu *
```

Each sibling file exports commands that carry the **full path from the root**:

```nu
# database.nu
export def "main db" [] {
  help main db
}

export def "main db connect" [host: string] {
  print $"connecting ($host)"
}

export def "main db migrate" [] {
  print "migrating"
}
```

Used from a script in the parent directory:

```text
# check.nu, next to the mytool/ directory
use ./mytool *

main db connect localhost
```

## Choosing the import form

`use` resolves at parse time: a missing module, or a name the module does not
export, fails before the script runs.

- `use ./mytool *` imports every exported command.
- `use ./mytool ["main db connect"]` imports one command. A name with spaces
  must be quoted inside the brackets.
- In `mod.nu` the form is `export use ./file.nu *`, which re-exports the
  siblings instead of keeping them local to the module.

## Rules for a multi-file tool

- `export def` in every submodule file; a plain `def` is invisible to `mod.nu`.
- The full path from the root in every command: `"main db connect"`, never
  `"db connect"`. A partial path defines a separate top-level command, and
  `main db connect` then fails with "Command `main` not found".
- Relative paths in `mod.nu`: `export use ./database.nu *`, not an absolute
  path.
- One prefix per file, and the same prefix in every file of the tool.
- One entry point: `export def main []` calls `help main`.

## Pitfalls

- `"main create" foo` at a call site is a parse error; write `main create foo`.
- A directory without `mod.nu` is not a module.
- A submodule command without the full path silently lands outside the tree.
- `def` instead of `export def` in a submodule drops the command from
  `export use ./file.nu *`.
- Subcommand names are strings, not identifiers; do not add a `main` prefix to
  one file and a custom prefix to another.
