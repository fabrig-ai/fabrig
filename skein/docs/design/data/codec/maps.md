Contract: the language of the maps files (`schema/*.maps`) that every tree's owners write beside their families' schemas, and the translation the generator writes from them; every maps file, each owner's by-hand translations and its domain types depend on it.

# Translation from maps files

How a family's generated records are translated to the domain's types and back. A maps file beside the schema says where the domain's side differs from the record's; `skein-codegen` writes the translation from the schema and the maps file into the crate that translates; the owner writes by hand only the shapes that are its own. The bytes are the schema's alone ([`schema.md`](schema.md)): a map moves no byte, bound, fingerprint or layout, and the schema's parser never reads it. `skein/tests/codec/schema/mapped.maps` uses every form below.

- **One maps file per family and crate that translates it:** `schema/<module>.maps` in that crate's directory, `<module>` the records' module name, and its generated module `src/generated/<module>.rs`. A crate whose every translated record is its own shape keeps none; no two crates share one.
- **Generated where the two sides match,** field by field and variant by variant, through nested declarations, options, lists and boxes; a **converter** where a scalar's meaning changes; **by hand** where the shape is the owner's own.

## The maps file

A text of lines. `#` starts a comment that runs to the end of its line;
blank lines count for nothing. A *name* is the schema's, as the schema
spells it: a declaration's, a field's or a variant's. A *path* is a Rust
path as the translation crate names it, and may start with an alias.

**The header,** before the first declaration line:

- `records PATH`: the family's generated record module
  as the translation crate names it. Once, required.
- `use ALIAS = PATH`: an alias for the rest of the file. Any number.
- `by hand PATH`: the module holding the owner's translations that
  generated code calls (By hand). Once, required where one is called.
- `context TYPE`: the type of the context that the by-hand functions
  marked `with context` take, and every generated function on the way
  to one passes on (Its functions). Once; required where a function is marked,
  and absent otherwise. `context mut TYPE` passes it by unique
  reference instead, for a by-hand function that works in it, such as
  the workspace a store converts a value in as it reads it; a file gives one form or the
  other.
- `refuses PATH`: a function the generated code calls, a converter's
  direction (Converters) or a by-hand pair's (By hand), that may refuse, so returns
  a `Result`; one not marked returns its value. Any number, each
  function once.
- `with context PATH`: a by-hand pair's direction that takes the
  context; one not marked takes none. Any number, each function once.
- `direction to record`, `direction to domain`: the direction of each
  mapped declaration whose line names none (Its functions). Once; absent, such a
  declaration is translated both ways.

A marked `PATH` names the function as the generated code calls it,
through the aliases: `s::text_to_domain`, `h::pattern_to_domain` for
`use h = crate::codec::notes`.

**Declaration lines,** one for each declaration the file maps and each
the owner translates by hand, in the schema's order:

- `record NAME = PATH [DIRECTION]`, `enum NAME = PATH [DIRECTION]`: the
  declaration mirrors the domain's struct or enumeration at `PATH`.
  `DIRECTION` is `to record`, `to domain` or `both ways`, over the
  header's `direction`. A declaration may have two lines, one `to
  record` and one `to domain`, each mirroring its own domain type, where
  the owner sends one type and receives another.
- `record NAME stands for FIELD [via PATH] [slice]`: a record of one
  field that the domain holds as that field's value, wherever it holds
  the record: a list of `Reference { task }` as a list of task numbers,
  a variant's payload `Words { words }` as the variant's bytes. `slice`:
  the field is a list the domain holds as a boxed slice (Records). It has no
  domain type and no functions of its own.
- `record NAME`: a variant's payload with no domain type, given a line
  only for its block (Enumerations).
- `record NAME by hand`, `enum NAME by hand`: the owner's own shape.

**A block** may follow `record NAME = PATH`, `record NAME` or
`enum NAME = PATH`: its items between `{` and `}`, one to a line or
separated by commas, in the schema's order.

- In a record: `FIELD [= NAME] [via PATH] [slice | boxed]`: the
  domain's field of that name, a converter for its value (Converters), and the
  domain's shape where it isn't the record's (Records).
- In an enumeration: `VARIANT [= NAME] [tuple [boxed]] [{ ... }]`: the
  domain's variant of that name, its payload held as one value (Enumerations),
  in a `Box`, and a block of the payload's fields for this variant
  alone.

**The domain's shape** is the record's unless a mark says otherwise:
`slice`, the domain holds a list as a boxed slice where the record holds
a `skein_lib::List`; `boxed`, the domain holds a declaration's value, or
a `tuple` payload, in a `Box`, whether or not the schema's `boxed` puts
one on the record's side. The generator reads nothing of the domain's
types, so the file says what the generated code converts.

What the file doesn't say matches by name (Matching). jig's notes family, for
its shape, its context and the marks of its by-hand `Pattern` left out:

```
records crate::notes_v1
use n = jig_domain_notes
use s = skein_codec::convert
by hand crate::codec::notes

record Segment stands for bytes
enum Last = n::Last { exact tuple, open tuple }
record Pattern by hand
enum Scope = n::Scope
enum Author = n::Author
record Reference stands for task
record Entry = n::Entry { changed via s::wall }
record Line = n::Line
enum Value = n::Record { entry tuple, line tuple }
record Row by hand
```

## Matching

### Records

- **Fields by name,** every field of both sides named, with no rest
  pattern: a field on either side with no counterpart fails the build of
  the generated module, at the function named for its declaration,
  whose line in the maps file names it too. `= NAME` names the domain's
  field.
- **A field's value,** by its type in the schema:
  - an integer, a boolean, bytes, text, a fixed array, a duration: the
    same value, cloned from the borrowed domain value on the way to the
    record;
  - a declaration: through that declaration's map: its generated
    functions, the owner's by-hand pair, or, for a record that stands
    for its field, that field's value;
  - an option: an `Option` on the domain's side, its value by the same
    rule;
  - a list: on the domain's side a `skein_lib::List`, or a boxed slice
    where the item says `slice`, each item by the same rule; a list
    whose count passes a `u32` refuses with `Bound` at the field;
  - a field of pieces: none; its record is the owner's (What stays by hand).
- **Boxes** are put on or taken off as the two sides have them: the
  schema's `boxed` on the record's, a `boxed` mark on the domain's, at a
  field or a `tuple` payload. Where both sides hold the same container
  or box, the generated code writes no conversion between them.
- **`via PATH`** passes the field's value, each value inside an option
  or a list, through the converter (Converters) instead.

### Enumerations

- **Variants by name:** the schema's `move_task` is the domain's
  `MoveTask`, the PascalCase the records' own variants take, unless
  `= NAME` names another. Every variant of both sides is named: one on
  either side with no counterpart fails the build.
- **A unit variant** is a unit variant.
- **A payload, inline by default:** the domain's variant is a struct
  variant holding the payload record's fields, matched as a record's
  (Records). A block on the variant renames or converts them for that
  variant alone, over the payload record's own block, so that one
  payload may serve several variants.
- **`tuple`:** the domain's variant holds one value: the payload's
  mapped domain type, or, for a payload that stands for its field, that
  field's value.

A variant's block belongs only to an inline payload; a `tuple` payload
goes through its declaration's own map; a payload record marked `by hand`
must be held `tuple`.

### What stays by hand

The owner's own shape, each declaration marked `by hand`:

- a record split, joined or flattened otherwise than the domain's; a
  positional tuple; a domain type with private fields or a checked
  constructor;
- a field with no counterpart: a default, a value taken from a key or
  from the context, a variant one side lacks;
- a list framed as pieces, or bounded by a budget of the owner's;
- a lookup, a remap, a check of the owner's or across fields.

A declaration the generator can't express is by hand; the grammar grows
only for a shape that recurs across owners.

## The generated module

### Its functions

- **Where:** `src/generated/<module>.rs` of the translation crate, or a
  directory below its `src/generated/` where the crate holds the
  family's records too; `<module>` the records' module name. Its first line reads
  `// Generated by skein-codegen from <family> <version> and its maps. Do not edit.`
  No comment ties a function to a line of the maps file: its name says
  its declaration, and a line number would move with every line above
  it.
- **A function for each direction of each mapped declaration** with a
  domain type, in the schema's order, both by default:
  - `<decl>_to_record(value: &D[, context: &C]) -> R`, or `Result<R, Problem>`;
  - `<decl>_to_domain(record: R[, context: &C]) -> D`, or `Result<D, Problem>`;
- **A direction's reach stays in it:** a function of one direction calls
  only functions of that direction, so each mapped declaration it
  reaches is generated in that direction too, or is the owner's (By hand).
  A function names every field of both sides and every variant the
  schema holds, so a field or a variant added to the schema, or a field
  added to the domain's type, fails the build of every direction that
  translates it; a variant added to the domain's enumeration fails a
  function `to record`, which matches on it, and no function `to
  domain`, which only builds it.
- **A function's signature is what it reaches,** each direction judged
  alone, through the generated functions it calls: it returns a
  `Result` when it reaches a list conversion that can refuse (Records) or a
  function marked `refuses`, and takes the context when it reaches
  a function marked `with context`. Otherwise it returns its value and
  takes no context, so no generated function wraps a value that can't
  fail or takes what it doesn't read. A by-hand pair's direction has
  the signature its marks say.

  A by-hand pair's `value` may take what `&D` dereferences to, such as
  `&[T]` when `D` is a boxed slice, because the generated call passes `&D`
  and the compiler coerces it, keeping clippy's `borrowed_box` quiet
  without an expectation.

  `<decl>` the declaration's name in snake case, `R` its record, `D` the
  domain's type, `C` the header's context (`&mut C` where the file gives
  `context mut`) and `Problem` the family's generated problem, a path
  and a reason.
- **Refusals:** a converter's reason at the field's path, as the
  records' `paths` module names it; a count past `u32` as `Bound` at its
  field; a by-hand or nested refusal unchanged. A value past its limits
  is the encoder's to refuse: translation checks no limit.
- **The context** reaches every by-hand function marked `with context`,
  through the generated functions on the way to it; no generated line
  reads it.
- **Plain step code** under the workspace's lints: matches on both
  sides, named fields, the converters, the by-hand pairs and its own
  functions. Its one allowance is the generated files' own: a pair of one line per field or
  variant whose body passes the lint's line bound carries
  `#[expect(clippy::too_many_lines, reason = "...")]`, emitted only
  there, as the records' emitter does. It defines and calls no generic helper; a
  domain's choice of container or box, which the maps file states,
  is bridged by `Box::new`, a move out of the box and `skein-lib`'s
  conversions between a `List` and a boxed slice, each written only
  where the two sides differ, so that no conversion is to its own type;
  `skein-codec`'s exception for generic helpers stays its codecs'.

### By hand

- **Called by generated code:** a `by hand` declaration that a mapped
  one reaches is translated by the owner's pair in the header's `by
  hand` module, with the names of Its functions and the signature its marks say:
  a direction that can refuse is marked `refuses`, one that reads the
  context `with context` (the maps file). The owner writes only the directions
  generated functions reach.
- **Calling generated code:** the owner's translation calls the
  generated pairs for what they cover. A family's root, its routing by
  key and its framing into bytes stay the owner's.
- **Otherwise free:** a by-hand declaration no generated function
  reaches keeps whatever shape its owner gives it.

## Converters

- **A pair of functions,** named by a path's stem: `via s::wall` calls
  `s::wall_to_record`, from the domain's value by reference to the
  record's, and `s::wall_to_domain`, from the record's value to the
  domain's. Each returns its value, or `Result<_, skein_codec::Reason>`
  where it can refuse, which the maps file marks `refuses`; the
  generated code adds the field's path. A converter takes no context.
- **Shared, in `skein_codec::convert`,** for `skein-lib`'s types and
  core's:
  - `wall`: `Wall` and its nanoseconds, a `u64`;
  - `time`: `Time` and its nanoseconds;
  - `duration`: `Duration` and its nanoseconds;
  - `token`: `Token` and its raw `u64`;
  - `text`: `Box<str>` and its bytes, refusing bytes that aren't UTF-8
    with `Utf8`.

  Only `text_to_domain` refuses, so a maps file that uses `text` marks
  it.
- **An owner's,** in its translation crate: a bit set and its integer, a
  newtype of the owner's and its number, a signed number and its bits.

## The generator's refusals

The generator writes nothing, and names the maps file's line and the
schema's name, for:

- a name the schema doesn't hold, or a declaration or item named twice;
- a declaration line or an item out of the schema's order;
- a header without `records`, or a by-hand pair to call with no `by
  hand` module;
- a `refuses` or `with context` naming a function the generated code
  doesn't call, or one named twice; `with context` without a `context`
  line, or a `context` line with no function marked;
- a mapped declaration that reaches, through a field or a `tuple`
  payload, a declaration with no line, or a payload record with no
  domain type;
- `stands for` on a record of more than one field, or naming a field it
  doesn't hold;
- `tuple` or a block on a unit variant; `via` on a field whose value is
  a declaration;
- a block on a `tuple` variant, or an inline payload whose record is
  `by hand`;
- `slice` on a field whose value, or an option's, isn't a list, or on a
  `stands for` whose field isn't one; `boxed` on a field whose value,
  or an option's, isn't a mapped declaration's domain type, or on a
  variant without `tuple`;
- a mapped record with a field of pieces;
- a direction on a line that has no functions (`stands for`, a
  payload's `record NAME`, `by hand`); `both ways` with no header
  `direction`; a second line for a declaration in a direction it
  already has;
- a function of one direction that reaches, through a field or a
  `tuple` payload, a mapped declaration not generated in that direction.
