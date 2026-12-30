# Pipelines

A pipeline moves one value through commands that each return a value. Rows
flow lazily, so a filter in front of `first` costs one row, not a table.
Checked on `nu 0.117.0`.

## Row conditions and closures

Commands such as `where`, `find`, `skip while`, and `take while` accept a row
condition or a closure. Both forms below keep the same rows:

```nu
let t = [[name size]; [a 200] [b 50]]

print ($t | where size > 100)
print ($t | where {|row| $row.size > 100})
print ($t | where {$in.size > 100})
```

### Row condition limits

A row condition only auto-expands a bare field name on the left of the
comparison:

```nu
let t = [[name size]; [a 200] [b 50]]
print ($t | where size > 100)                      # expands to $it.size > 100
print ($t | where name =~ "a")                     # expands to $it.name =~ "a"
print ($t | where ($it.name | str uppercase) == "A")   # $it is required here
```

- It cannot be stored in a variable; a closure can.
- Only a bare field access on the left side expands.
- A subexpression needs an explicit `$it`.

A closure can be stored and reused, and takes its row as a parameter or as
`$in`:

```nu
let t = [[name size]; [a 200] [b 50]]
let big = {|row| $row.size > 100}
print ($t | where $big)
```

Choose the row condition for simple field comparisons and a closure for
anything else.

## Lazy and eager

A pipeline streams unless something forces the whole list into memory.

```nu
# lazy: rows flow, only the first rows are produced
^ls /usr/bin | lines | where $it =~ "git" | first 10

# eager: the rows are held so several commands can read them
let rows = (^ls /usr/bin | lines | where $it =~ "git")
print ($rows | first 10)
print ($rows | length)
```

- Streaming fits one pass over a large file or stream.
- Materialise into a `let` when you read the same data more than once, or the
data is small. A small table read twice is faster from a `let` than re-read
from disk.
- Nushell has lists, not arrays: there is no cheap random access, so do not
plan on indexing into a large table.

## `each` and its flags

`each` runs the closure once per item and collects the results.

```nu
print ([1 2 3] | each {|x| $x * 2})              # [2 4 6]
```

`--flatten` streams the items out of each nested result instead of collecting
one list per item:

```nu
print ([[1 2] [3 4]] | each {|x| $x})           # [[1, 2], [3, 4]]
print ([[1 2] [3 4]] | each --flatten {|x| $x}) # [1, 2, 3, 4]
```

`--keep-empty` keeps a `null` for each item that produced nothing:

```nu
print ([1 2 3] | each {|e| if $e == 2 { "found" }})              # [found]
print ([1 2 3] | each --keep-empty {|e| if $e == 2 { "found" }}) # [null, found, null]
```

Without the flag the empty results are dropped, so positions no longer line up
with the input list.

## `reduce`

`reduce` folds a list to one value. Without `--fold` the first element is the
starting accumulator:

```nu
print ([1 2 3] | reduce {|it, acc| $acc + $it})          # 6
print ([1 2 3] | reduce --fold 10 {|it, acc| $acc + $it}) # 16
```

The accumulator comes second in the closure.

## `par-each`

`par-each` runs the closure on several threads.

```nu
print ([1 2 3 4 5] | par-each {|x| $x * 2} | sort)   # [2, 4, 6, 8, 10]
print ([1 2 3 4 5] | par-each --threads 2 {|x| $x * 2} | sort)
```

**It does not keep input order.** On `nu 0.117.0` the same call returned
`[2, 4, 10, 6, 8]` for `[1 2 3 4 5]`. Sort the result, or use `each`, whenever
the position of an item carries meaning.

Use `par-each` for independent work that is slow per item: HTTP requests, file
reads, or CPU-heavy transforms. Avoid it for:

- a short list, where thread setup costs more than the work;
- work with side effects, since the order of those effects is not defined;
- work whose result must stay in input order;
- items that share state or a lock.

## Table verbs

```nu
let users = [[name age]; [alice 30] [bob 25]]

print ($users | where age > 25)                 # filter rows
print ($users | select name)                    # keep columns
print ($users | reject age)                     # drop a column
print ($users | rename -c {name: who})        # rename a column
print ($users | insert active true)             # add a column
print ($users | update age {|r| $r.age + 1})     # change a column
print ($users | upsert city {|r| "NYC"})         # add or change
```

`insert` fails when the column exists; `update` fails when it does not;
`upsert` does both.

## Merge, transpose, group

```nu
print ({a: 1} | merge {b: 2})                   # right-biased: right wins
print ({a: 1, b: 2} | transpose key value)
print ([{a: 1 b: 2} {a: 3 b: 4}] | group-by a --to-table)
```

`transpose` turns record keys into a `key`/`value` table, which is the way to
walk a record's fields.

## Walking a table

```nu
print ([10 20 30] | enumerate)                  # index plus item
print ([1 2 3 4 5] | window 3)                  # [[1,2,3], [2,3,4], [3,4,5]]
print ([1 2 3 4 5] | chunks 2)                  # [[1,2], [3,4], [5]]
```

`skip while` and `take while` take a closure over the item:

```nu
print ([1 2 3 4] | skip while {|x| $x < 3})      # [3, 4]
print ([1 2 3 4] | take while {|x| $x < 3})      # [1, 2]
```

`window` overlaps its windows; `chunks` does not, and the last chunk may be
short.

Flattening across files is the common streaming shape:

```nu
glob **/*.nu | each --flatten {|f| open $f | lines | find "export def"}
```

## Pitfalls

- `par-each` returns items in completion order, not input order.
- A row condition cannot be stored in a variable; store a closure.
- `each` on a record passes the whole record as one item.
- Without `--keep-empty`, `each` silently drops items that produced nothing.
- `filter` is not a command: `| filter ...` fails with "Command
  `filter` not found". Use `where`.
- Re-reading a file in two pipelines is usually a bug; bind it to a `let`.
