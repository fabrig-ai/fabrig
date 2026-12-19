# Codecs from schemas

## Purpose

How an application protocol built on skein encodes its records, and how a value written at one layout of its schema is read at another. A schema text gives each record's fields and bounds; skein's generator turns it into plain Rust codecs, limits and bounds, and `skein-codec` holds what the generated code shares and reads schemas and records at run time. Codecs carry the bodies of a framed channel and the records kept in files and stores, for every tree.

## Ideas

- **Schema:** one text per family at one frozen version, the specification of its bytes ([`schema.md`](schema.md)). Design names records and bounds; the schema gives the bytes.
- **Generated, not written:** records with public fields, limits whose ceilings are the schema's bounds, measured encoding, bounded decoding with typed problems naming a path, and bounds tables, as one helper call per field into `skein-codec`. The module is kept in the repository and checked for drift.
- **Limits:** a side's limits may be lower than the ceilings, never higher; encoding and decoding check each value against its limit, so nothing past a ceiling becomes bytes or decodes.
- **Fingerprint:** a SHA-256 of what the bytes are, never of names; a family's names a build's layout of it, a value type's names a value's ([`fingerprints.md`](fingerprints.md)).
- **Plan:** a pass over a value's bytes, derived from two layouts' texts in Read or Keep mode, that gives the other layout's bytes or refuses that value ([`layouts.md`](layouts.md)); what no plan derives is its owner's written converter.
- **Generic value:** an index over a record's bytes, decoded from any text read at run time with the generated decoder's checks, for readers of a layout no generated code reads.
- **Maps file:** says where an owner's domain types differ from a family's records; the generator writes the translation between them ([`maps.md`](maps.md)).
- **Pieces and holds:** a collection bounded by its bytes in all travels as one `bytes` field of length-prefixed items; a record of another family travels as `bytes` that say what they hold.

## Invariants

- One value has one encoding; decoding refuses any other, so what decodes encodes back to the same bytes.
- Every length comes before its bytes and is checked against its limit and what is left before anything is allocated; types form a tree of fixed depth, so nothing recurses on a peer's choice.
- A family's version never moves: a change of layout is made in its current text alone and is named by its fingerprint. Generated code reads and writes its current layout only and refuses another version.
- An owner keeps its families' current texts alone, no older text, patch or list of layouts: a store's registry and a peer's opening carry another layout's text.
- Only generated code implements `Record`, and nothing outside `skein-codec` implements its `Field`; a boundary test holds both.
- No generated line spells a position in its family, so inserting a declaration changes only its own lines and those that name it; `LAYOUT` is the one line every change of layout moves.
- The schema parser is step code, bounded and non-recursive, and the generator reads schemas through it, so a text means at run time what it meant to the build.
- No family keeps golden bytes but the `every` fixture; every other test builds its values from a schema text.

## Edges

- **lib:** `skein-codec` depends on lib alone and builds for wasm as lib does; durations, `Secret`, `List`, `Reader` and `Buffer` are lib's.
- **The channel** carries encoded bodies; their layouts are their owner's to judge.
- **Stores** (jig's and temper's) keep each value's layout, run a plan on each value read at another, and call an owner's written converter in a written job.
- **Wires:** jig's engine builds plans each way at a worker's opening; a client at another layout is refused by name.
- **Every tree's owners** keep schema texts, maps files, generated modules, bounds files and drift tests.
- **The merge job** regenerates a conflicted module from `tools/merge/codecs.txt`'s rows by running the command.

## Decisions

- Generate each family's codec as plain subset Rust calling `skein-codec`'s generic helpers, rather than write codecs by hand: the helpers are written once under lib's exception and tested hard, and the generated code defines no generic item, closure or macro.
- Freeze versions and name layouts by fingerprint: two goals changing one family never collide on a number.
- Convert by plans over bytes, derived from both texts, rather than code kept per layout or a generic value: no old code is kept, and a plan has no notion of older or newer.
- Defaults, former names, tombstones and `droppable` live in the schema, so a layout converts to the next with nothing beside the text.
- One pin, the `every` fixture's golden files, rather than goldens per family: a field's bytes follow from its kind alone.
- Bounds are data walked by `skein-codec`, never arithmetic in generated code; the drift test writes the bounds file, since only the compiler knows type sizes.
- A trait method keeps its `limits` parameter in every implementation, though a scalar's reads none: nested calls and a frame's writer need one signature.
- An option of an option generates `Option<Option<T>>` as a public field, which clippy's `option_option` leaves alone in exported items; the generator makes no other shape for it.
- A codec crate is named for its owner and holds generated code with its texts and drift test; a family past 20,000 generated lines has a crate of its own; no package holds generated record code beside other workspace dependencies.
- A maps file's grammar grows only for a by-hand shape that recurs across owners.

## In the code

- `skein-codec`: `Record`, `Field`, `Reason`, `Problem` and `Path`; `bounds`, `piece`, `convert`; `schema` (parser, checks, fingerprints, `prepare`), `value` (generic values), `layout` (plans).
- `skein-codegen` (`skein/testing/skein-codegen`): `parse`, `generate`, `translate`, `drift`, `fixed_values`, `largest`, `values`, `bounds_text`, `CONSTRUCTS`; its binary, `skein-codegen <schema>... [<maps>] <out-dir>`, writes one module and exits 2 on a failure.
- `skein-codec-memory`: each owner's memory check of its largest decoded values against its decoded bounds.
- `skein/tests/codec`: the `every` fixture and its goldens, the `mapped` maps fixture, and the suites.
- Owners: `*-codec` crates (`skein-oauth-codec`), and families' own crates (`smith-charter`, `jig-protocol-store-people`).

## Contracts

- [`schema.md`](schema.md): the schema language and the bytes it fixes, with versions.
- [`fingerprints.md`](fingerprints.md): what a fingerprint covers and its encoding.
- [`layouts.md`](layouts.md): which changes between layouts convert, in each mode, and how.
- [`maps.md`](maps.md): the maps files' language and the translation it generates.
- Schema files: each owner's `schema/*.schema`, and the forms they pin: `skein/tests/codec/schema/every-v3.schema` with its goldens in `skein/tests/codec/golden/`.

## Open questions

- What is asked for and not built, and the questions that await the user: [`unbuilt.md`](unbuilt.md).
