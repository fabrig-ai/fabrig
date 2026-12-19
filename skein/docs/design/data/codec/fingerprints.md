Contract: what a family's and a value type's fingerprint cover and their byte encodings; stores that name each value's layout by one, peers that state their wires' layouts by one, and every generated module's `LAYOUT` depend on it.

# Codecs from schemas: fingerprints

Golden digests pin both encodings: `skein-codec`'s step tests (`skein/crates/skein-codec/src/schema/fingerprint/`) and the `every` and `secrets` fixtures' literals (`skein/tests/codec/tests/suite/fingerprint.rs`). A change of either encoding is a reviewed diff there.

## What a fingerprint covers

- **Of the layout, not the names.** A declaration's fingerprint is a SHA-256 (lib's) over a canonical encoding of what its bytes are: record or enumeration, `versioned` and the family's version, each field's type in order (its kind and width, a `fixed` length, a bound, `list` and `option`, text, bytes or secret, what a `bytes` holds), the variants' payloads in order, and each named type by its own fingerprint. Names, former names, defaults, tombstones, `droppable`, comments, the text's layout and `boxed` are not in it. A record held from another family is named by its family and type, since its layout is that family's.
- **A family's fingerprint** is over all its declarations', in the text's order, including those no other declaration names: the schema text is the unit, and any declaration may be a root, which only its owner's use says. A declaration added, dropped or moved moves it, as a declaration's own change does. It names a build's layout of the family, as a wire's peers state it, and is each generated module's `LAYOUT`.
- **A rename moves no fingerprint.** Its former names stay in the current text ([`schema.md`](schema.md)), so that a plan between two layouts never mistakes a rename for a part dropped and another added ([`layouts.md`](layouts.md)).
- **A family's fingerprint is not a value type's layout.** Two builds whose family fingerprints are equal need no plan; where they differ, each value type is planned by its own layout (below), so a change to one declaration moves the layouts of the value types that reach it alone.

## The encoding

A fingerprint is the SHA-256 of a byte string that starts with the encoding's version, 1, so that a later encoding is never mistaken for this one. Integers are big-endian; a fingerprint inside another is its 32 bytes.

```
fingerprint = SHA-256(0x01 · layout)
layout      = record | enumeration | family
record      = 0x01 · (0x00 | 0x01 · u16 version) · u32 count · type*
enumeration = 0x02 · u32 count · (0x00 | 0x01 · fingerprint)*
family      = 0x03 · u32 count · fingerprint*
type        = 0x01 u8 | 0x02 u16 | 0x03 u32 | 0x04 u64
            | 0x05 bool | 0x06 duration
            | 0x07 · u32 N               fixed N
            | 0x08 · u32 N               secret N
            | 0x09 · u32 N               text N
            | 0x0a · u32 N · held        bytes N
            | 0x0b · u32 N · type        list N, then its item
            | 0x0c · type                option, then its value
            | 0x0d · fingerprint         a named declaration
            | 0x0e · u32 N · held        secret N that says what it holds (held never 0x00)
held        = 0x00                       nothing said
            | 0x01 · u32 n · family · u32 n · name     holds
            | 0x02 · fingerprint         pieces of a declaration
```

- A record's types are its fields', in order; an enumeration's entries its variants', 0 for none and 1 with the record's fingerprint; a family's its declarations', in order.
- The `version` is the family's, in a `versioned` record only: a family with no versioned record has the same fingerprints at every version.
- A plain `secret N` keeps `0x08`, and one that says what it holds takes `0x0e` with its `held`, so no family's fingerprint moves for the word until it uses it.
- Each production starts with a byte of its own and ends where its grammar says, so two layouts' bytes are equal only when the layouts are.

## A value type's layout

A store that names each value's layout names it by the layout of the value's **value type**: a root declaration of the family, and, where the root is broad, the one variant of its leading enumeration that the value's key says it holds. For example, a schema with `record Envelope { value: Entry }` and `enum Entry { book: Book, note: Note }` has a broad root: a book's layout is `Envelope` with `Entry` at `book` alone, so a change to `Note` moves the book's layout not at all.

- **The root,** a declaration and, optionally, a variant: the variant may be given only when the declaration is broad, one with a leading enumeration (an enumeration itself, or a record whose first field's type is an enumeration with no `list` or `option` level), and names a variant of that enumeration. Any other root takes none. A broad root without one is the declaration whole, every variant of its enumeration, encoded as `value`: the root of a value type whose keys do not tell its variants apart. A variant where none is taken, or one its enumeration lacks, is refused.
- **Without the family's version.** A `versioned` record is encoded by its flag alone: a value type's layout is the shape of its bytes, whatever version its head names.
- **What a value holds, resolved.** A `bytes N holds F T` (or a `secret` that says so) whose family `F` the caller gives is encoded by `T`'s own layout in that text, so a change to a held record moves the layout of every value type that holds it, and a plan converts it with its holder. One the caller does not give is encoded as the family encoding names it, by family and type. A held text's own holds resolve among the same texts, to a depth of 4 (`MAX_HELD`); deeper is refused.
- **Everything else as the family encoding:** a layout's fingerprint equals another's only when every value of one is, byte for byte, a value of the other but for versioned heads.

```
layout      = SHA-256(0x02 · value)        # the encoding's version, 2
value       = record' | enumeration'        # the root's
record'     = 0x01 · (0x00 | 0x01) · u32 count · type'*   # versioned by its flag alone
enumeration' = 0x02 · u32 count · (0x00 | 0x01 · inner)*
restricted  = 0x04 · u32 index · (0x00 | 0x01 · inner)    # a broad root's leading enumeration at its variant
type'       = as the family encoding's type, each named declaration 0x0d · inner, each held' in place of held
            | 0x0f · restricted                           # a broad record's first field, at its variant
held'       = held                                        # the family encoding's, for a family not given, and pieces by inner
            | 0x03 · inner                                # holds F T, F given: T's layout
inner       = SHA-256(0x02 · record' | 0x02 · enumeration')  # a declaration's, by this encoding
```

A broad enumeration root at a variant is `restricted` in place of `value`; a broad record root at a variant is `record'` whose first type is `0x0f · restricted`; a broad root without one is `value`, as any other root. `index` is the variant's place in its enumeration, which its tag is, so two layouts that put the variant at two tags differ.
