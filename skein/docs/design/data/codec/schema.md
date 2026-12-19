Contract: the schema language every tree's `schema/*.schema` files are written in, and the bytes it fixes for each record; old stores' records, other processes' messages, every tree's schema files and the generated code depend on it.

# Codecs from schemas: the schema and its bytes

A schema text is one version of a family: each record's fields, their types and their bounds. The texts themselves are each owner's `schema/<family>-v<N>.schema`, a split family's further parts `schema/<family>-v<N>-part<K>.schema`, read after the first in their order. `skein/tests/codec/schema/every-v3.schema` uses every construct, and its golden files in `skein/tests/codec/golden/` pin the bytes below for every family. This document keeps what those files can't say.

## An example

```
family smith-charter 1

record Section {
    title: text 256
    body: text 65536
}

enum Effect { read, write }

record HostTool {
    name: text 64
    description: text 4096
    input: bytes 65536
    effect: Effect
    deadline: duration
}

record Report {
    fields: list 32 Field
}

enum Form {
    report: Report
    failure
}
```

## The bytes

| Type | Encoded as | In Rust |
|---|---|---|
| `u8`, `u16`, `u32`, `u64` | fixed width, big-endian | the same |
| `bool` | a byte, 0 or 1 | `bool` |
| `duration` | a `u64` of nanoseconds | `lib::Duration` |
| `fixed N` | N bytes | `[u8; N]` |
| `bytes N` | a `u32` length, then at most N bytes | `Box<[u8]>` |
| `secret N` | as `bytes N` | `lib::Secret` |
| `text N` | a `u32` length, then at most N bytes of UTF-8 | `Box<[u8]>`, checked UTF-8 |
| `list N T` | a `u32` count, then at most N items | `lib::List<T>` |
| `option T` | a byte, 0 for none or 1 for some, then the value | `Option<T>` |
| a record | its fields, in order | a struct |
| an enumeration | a byte tag, the variants numbered in order from 0, then the variant's record, if it has one | an enum; a `boxed` variant's record in a `Box` |

- **Canonical.** One value has one encoding, and decoding refuses any other, so what decodes encodes back to the same bytes.
- **Durations, never times.** A time means something only on its writer's clock. A peer turns a duration into a deadline on its own clock.
- **Every field is present.** An absent value is an explicit `option`. A value's bytes hold every field of its layout, whatever its default.
- **A record marked `versioned`** starts with its family's version, a `u16`. A reader of bytes kept elsewhere learns from it which code reads them.
- **A variant holds one record, or nothing.** The record seals its own bounds, which an enum variant's fields could not.
- **A variant marked `boxed`** (`report: boxed Report`) holds its record in a `Box`, and its bytes are the record's as they would be. Its owner marks a variant whose record is much larger than its siblings', where the workspace's lints report it. Like `secret`, the word changes the Rust type and not the bytes, so marking a variant or unmarking it moves no golden bytes and no version.
- **A credential is a `secret N`,** never `bytes N`: a token, a key, a secret, a grant's value. Its bytes cross as `bytes N` would; its type, lib's `Secret`, shows only its length in `Debug`, so a record that holds one is printed, logged or traced without it.
- **A type uses only types declared before it.** The types form a tree, and decoding nests to a fixed depth.
- **No imports.** A record of another family, such as a charter carried in a channel's body, travels as a `bytes N` field and is decoded by its own family's code.
- **A sum crosses as one piece.** Where an owner bounds a collection by its bytes in all, not by its count times its largest item, the collection is one `bytes N` field, N the owner's sum: its items each after a `u32` length, each item decoded by its own type's code as the reader splits the piece. A piece whose lengths do not end exactly at its end is refused as malformed.
- **A `bytes` field says what it holds,** when it holds a record or pieces: `refusal: bytes 517 holds jig-store-people Refusal` holds a record of another family, named by its family and type; `segments: bytes 65536 pieces Segment` holds pieces whose items are a type of this schema, declared before. The words change neither the bytes nor the Rust; they let a layout plan convert the field with its holder. A field of a stored family or a wire whose bytes are a record or pieces says so. A `secret N` may say so too, `secret N holds skein-oauth SavedToken`, and stays a secret.

## Defaults, former names and tombstones

None of these moves a byte, the generated code, a golden byte or a fingerprint: they speak only to a plan between layouts ([`layouts.md`](layouts.md)).

- **A default is the value another layout's records take** for a field their layout lacks, written after the type: `infrastructure: u32 = 0`. An `option` without one defaults to none. Its forms, each checked against the field's type and encoded once, as the text is read: a decimal word for an integer or a duration's nanoseconds, `true` or `false`, `0x` and lower-case hex for `fixed` and `bytes` (`0x` alone for pieces), a quoted text, `[]`, `none` or `some` and a value, a variant without a record by its name. A record, a variant with one, a `secret` and a `bytes` that holds a record take none: a field of those an older layout lacks is a written change.
- **Former names:** a declaration, a field or a variant may name what it was called, `was` and one name after its own, repeated: `record Task was Job {`, `assignee was owner: u32`, `paused was suspended was halted`. A former name is none of its scope's current names (the declarations', a record's fields', an enumeration's variants') and none of its other former names; it stays as long as a store may hold a layout that spells it.
- **A tombstone keeps a dropped field in its record's text:** `dropped hint: text 256 = ""`, the word `dropped`, then the field as it was, its former names among it, and its default, which it must have. It takes no bytes: it lets a plan toward a layout that still has the field write a value there, in either mode. Its type is one that takes a default; its name and former names are none of its record's fields' names or former names, nor another tombstone's. It stays until fabrig keeps no code for a layout that has the field.
- **`droppable`** before a field's name, `droppable hint: text 256`, lets a plan in Keep mode from this layout drop the field whatever its value, where the target lacks it.
- A build before these words refuses a text that uses them, so a family's schema uses them only once every deployed build that may be handed its text reads them.

## The grammar

```
schema      = "family" family version declaration*
declaration = ["versioned"] "record" name former* "{" field* "}"
            | "enum" name former* "{" variant* "}"
field       = ["droppable"] name former* ":" type ["=" default] [","]
            | "dropped" name former* ":" type "=" default [","]   # a tombstone
variant     = name former* [":" ["boxed"] name] [","]
former      = "was" name
default     = "none" | "some" default | "[" "]" | word | text
type        = "u8" | "u16" | "u32" | "u64" | "bool" | "duration"
            | "fixed" bound | "secret" bound [held] | "text" bound
            | "bytes" bound [held]
            | "list" bound type | "option" type
            | word                        # a declaration declared before
held        = "holds" family word | "pieces" word   ; after a bytes or a secret bound
```

- **Tokens:** words of ASCII letters, digits, `_` and `-`; the marks `{`, `}`, `:`, `,`, `=`, `[` and `]`; a text, `"` then bytes of UTF-8 other than `"`, `\` and control bytes, then `"`, a `#` among them one of its bytes; whitespace between them. `#` elsewhere starts a comment that runs to the end of its line. Any other byte outside a comment or a text is refused, before the grammar is read.
- **Words:** a `name` starts with a letter or `_` and holds letters, digits and `_`; a `family` holds letters, digits, `_` and `-`; a `bound` is a decimal `u32` and a `version` a decimal `u16`.
- **`was`** after a name or a former name starts a former name, so that a variant's former names never run into the next variant's name. A field named `was` follows its record's `{` or the field before it; a variant named `was` after another variant follows a comma.
- **`dropped` and `droppable`** at a field's start begin a tombstone or mark the field, unless a `:` or `was` follows them: then they name the field, as `dropped: u64` does.
- **`holds` and `pieces`** after a `bytes` or `secret` bound start its `held` clause, unless a `:` follows them: then they name the next field.
- **A default** ends where the next field's name starts.
- **Bounded:** a text of at most 1,048,576 bytes (`MAX_TEXT`) and 4,096 declarations (`MAX_DECLARATIONS`), refused past either.
- **Lines** count from 1, one more after each `\n`. A refusal of the grammar has the line of its token, or the text's last line at its end; a refusal of the layout, the line of the field, variant or declaration it names. A text with several faults gives the first by pass: characters, then the grammar, then the layout, then the generator's names.

## What a text must hold

Each declaration, in order:

- a record: each field's name not used before in the record, each name its type reaches declared before the record, and its worst case, and the record's up to it, within `u64`;
- an enumeration: 1 to 256 variants, each name not used before in it, each payload a record declared before;
- the declaration's name not used before in the schema;
- its encoded worst case within `u32`.

Then the former names and defaults as above; `holds` names another family's type, which the schema cannot check. The generator adds the checks only Rust needs: names that are Rust identifiers of the right case and no keyword, no field named as a generated method, each generated name used once, and no type named `Path`, `Problem` or `Record`.

## What decoding refuses

The generated decoder and a generic value refuse the same bytes, at the same path, for the same reason, each bound at its limit:

- **A versioned record** reads its version first: too short is `Short` at its version, another than the schema's is `Version`. Then its fields in order.
- **An enumeration** reads its tag: too short is `Short` at its tag, one past its variants `Tag`. Then the variant's record, if it has one.
- **A field's value**, at the field's path, whatever list or option holds it:
  - an integer, a duration or `fixed N`: too short is `Short`;
  - `bool`: too short is `Short`, a byte past 1 is `Bool`;
  - `bytes N`, `secret N` and `text N`: a length too short to read is `Short`, past N `Bound`, past the bytes left `Short`; text not UTF-8 is `Utf8`;
  - `list N T`: a count too short to read is `Short`, past N `Bound`, and past the bytes left divided by T's fewest bytes `Short`, when those are at least 1; then each item;
  - `option T`: its byte too short is `Short`, 0 is none, 1 is T, any other `Tag`.
- **The root** refuses bytes left over with `Trailing`.
- A piece whose item lengths do not end at its end is `Malformed`.

## Versions

- **Every family's version is frozen** at its header's: a change of layout is made in the family's current text alone and moves no version, whether it is stored, sent or both. So two changes to one family's layout never collide on its version.
- **A layout is its fingerprint** ([`fingerprints.md`](fingerprints.md)). Two builds whose fingerprints are equal lay the family out alike, and nothing converts between them.
- **A reader reads one layout,** its current text's; a versioned record's head holds the header's version, read first, another refused. A writer writes its current layout only. A value at another layout reaches generated code only once a plan has converted it ([`layouts.md`](layouts.md)).
- **The other layout's text travels with the data or with the peer,** never in the repository: a store's registry holds the text of every layout a value is at and converts each value as it is read; a worker sends its wires' texts at its opening, and the engine converts each message both ways; a client whose layouts differ from the engine's is refused by name at its hello and reloads. An owner keeps its families' current texts alone.
- **What no plan derives** is its owner's written converter. A dropped field keeps a tombstone. Each is kept only while something deployed is at the layout that needs it.
- **Formats outside the store's registry are fixed** at their versions: a change to one brings, in its own landing, how the deployed store gets there.
- **On a channel,** the framing's version is agreed at its opening, and the bodies carry no version of their own: their layouts are their owner's to judge and convert.
