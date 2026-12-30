# API Guidelines Checklist

One line per rule, distilled from the rust-lang API Guidelines (rust-lang.github.io/api-guidelines/). Full rationale lives in the guideline pages.

## Naming
- **C-CASE** — RFC 430 casing: snake_case functions, modules, and variables; CamelCase types; SCREAMING_SNAKE constants.
- **C-CONV** — `as_` for cheap reference-to-reference conversions, `to_` for expensive or copying conversions, `into_` for consuming conversions.
- **C-GETTER** — getters drop the `get_` prefix: `fn name(&self)`.
- **C-ITER** — iterator producers are named `iter`, `iter_mut`, `into_iter`.
- **C-ITER-TY** — iterator type names mirror their producing method.
- **C-FEATURE** — cargo feature names contain no placeholder words.
- **C-WORD-ORDER** — names keep a consistent word order across the crate.
## Interoperability
- **C-COMMON-TRAITS** — implement the common traits eagerly where they apply: `Debug`, `Clone`, `Default`, `PartialEq`/`Eq`, `PartialOrd`/`Ord`, `Hash`.
- **C-CONV-TRAITS** — conversions go through `From`/`AsRef`/`AsMut`; provide one lossless base conversion and delegate the rest.
- **C-COLLECT** — collections implement `FromIterator` and `Extend`.
- **C-SERDE** — serializable data structures implement serde `Serialize`/`Deserialize`.
- **C-SEND-SYNC** — types are `Send` + `Sync` where possible.
- **C-GOOD-ERR** — errors implement `Error` + `Display`, carry actionable data, and avoid empty `Other` catch-alls.
- **C-NUM-FMT** — binary number types provide `Hex`/`Octal`/`Binary` formatting.
- **C-RW-VALUE** — generic reader and writer functions take `R: Read` and `W: Write` by value.
## Macros
- **C-EVOCATIVE** — macro input syntax evokes the output shape.
- **C-MACRO-ATTR** — macros compose well with attributes.
- **C-ANYWHERE** — item macros work wherever items are allowed.
- **C-MACRO-VIS** — item macros support visibility specifiers.
- **C-MACRO-TY** — macro type fragments stay flexible.
## Documentation
- **C-CRATE-DOC** — crate-level docs are thorough and start with a working example.
- **C-EXAMPLE** — every public item carries a rustdoc example.
- **C-QUESTION-MARK** — doc examples use `?`, never `try!`, never `unwrap()`.
- **C-FAILURE** — function docs state error, panic, and safety conditions.
- **C-LINK** — prose uses intra-doc links to referenced items.
- **C-METADATA** — Cargo.toml carries the full metadata set: description, license, repository, keywords, categories.
- **C-RELNOTES** — release notes document every significant change.
- **C-HIDDEN** — rustdoc hides unhelpful implementation detail.
## Predictability
- **C-SMART-PTR** — smart-pointer wrappers add no inherent methods; reimplement or expose the inner value.
- **C-CONV-SPECIFIC** — conversions live on the most specific type involved.
- **C-METHOD** — obvious-receiver operations are methods; free functions otherwise.
- **C-NO-OUT** — no out-parameters; return values.
- **C-OVERLOAD** — operator overloads behave like the built-ins, or do not exist.
- **C-DEREF** — only smart pointers implement `Deref`/`DerefMut`, not as pseudo-inheritance.
- **C-CTOR** — constructors are static inherent methods: `new`, `from_...`.
## Flexibility
- **C-INTERMEDIATE** — expose intermediate results so callers avoid duplicate work.
- **C-CALLER-CONTROL** — let the caller decide where data is copied and placed; accept borrowed or `impl Into` types.
- **C-GENERIC** — minimize parameter assumptions through traits and generics.
- **C-OBJECT** — traits intended for trait objects stay object-safe.
## Type safety
- **C-NEWTYPE** — newtypes encode static distinctions: units, domains, ids.
- **C-CUSTOM-TYPE** — arguments with meaning use dedicated types, not `bool` or `Option`.
- **C-BITFLAG** — flag sets use the bitflags pattern, not bare enums.
- **C-BUILDER** — complex values with many optional fields get a builder.
## Dependability
- **C-VALIDATE** — functions validate their arguments.
- **C-DTOR-FAIL** — destructors never fail or panic.
- **C-DTOR-BLOCK** — potentially blocking destructors offer non-blocking alternatives.
## Debuggability
- **C-DEBUG** — every public type implements `Debug`.
- **C-DEBUG-NONEMPTY** — `Debug` output is never empty.
## Future proofing
- **C-SEALED** — traits meant for internal use are sealed.
- **C-STRUCT-PRIVATE** — struct fields stay private; the API is constructors plus methods.
- **C-NEWTYPE-HIDE** — inner implementation details hide behind the newtype boundary.
- **C-STRUCT-BOUNDS** — data structures do not duplicate derived trait bounds.
## Necessities
- **C-STABLE** — a stable crate has stable public dependencies.
- **C-PERMISSIVE** — the crate and its dependency tree are permissively licensed.
