# `.temper/areas.toml`, a project's areas

Provisional, 2026-11-30, from `../draft/archive/temper-dir-settings.md`, sections
3.3, 4.2, 6 and 8 (`../draft/archive/temper-dir-settings.execution.md`, S2). What
a project's `.temper/areas.toml` says: its areas' names and what each
covers in words, in order, the part of kind 14 that describes how its
findings are sorted. Its form is read here, and the checks it adds to the
judgement of `.temper/` (`temper-dir.md`, 8) are section 4's. How the
project's areas are taken from it, each owned by kind 14's owner of its
name, and how kind 14 is judged while it holds them, is
`../domain/areas.md`, sections 2 and 4.

## 1. In one page

- **What it holds** (2): kind 14's areas' `name` and `words`, in the
  file's order, which is the areas' order. Their owners stay kind 14's,
  keyed by name; no other setting moves into it.
- **A method file of the home** (`temper-dir.md`, 2 and 6): read from the
  project's home repository alone, kept in the home's revision with
  `ways.toml`, `ways/` and `charters/`, and refused in any other
  repository.
- **Present, it holds every area:** a home whose last good revision holds
  it gives the project the file's areas alone, kind 14's names and words
  ignored; a file with no `[[areas]]` gives the project none.
- **The checks** (4): its form and format, at most 16 areas, each name a
  name and unique, each `words` within kind 14's bounds; each fault
  `FILE:LINE: why`.
- **Written out** (5): kind 14's names and words write out as a file that
  reads back to them, for Ask temper to propose.
- **Format 1** (6); no stored value or setting moves (7).

## 2. The file

TOML, read by `skein-toml` (`skein/docs/design/data/toml.md`), at most
65,536 bytes, at `.temper/areas.toml` alone, a regular file
(`temper-dir.md`, 2). Its keys at format 1:

| Key | Its value | Absent |
|---|---|---|
| `format` | a whole number from 1 (`temper-dir.md`, 7) | 1 |
| `areas` | an array of tables, each an area (3), in the areas' order | no areas |

- **An unknown key is a fault,** at any depth, naming its line, as in
  `ways.toml` (`temper-dir.md`, 3.1): ``.temper/areas.toml:4: unknown key
  `owner`: an area's owner is a setting, kind 14's``, the words after the
  key's for `owner` alone. A key a later design adds reads from the build
  that adds it, and an older build refuses it
  (`configuration/file-formats.md`, 4).
- **A value of another type** is a fault naming its key and what it must
  be: ``.temper/areas.toml:3: `areas`: an array of tables``.
- **A key an area needs and lacks** is a fault at its table's header line:
  ``.temper/areas.toml:7: `[[areas]]` has no `words` ``.

## 3. An area

Kind 14's area (`../domain/areas.md`, section 2), its owner left out:

| Key | Its value | Absent |
|---|---|---|
| `name` | a name (`temper-dir.md`, 4): 1 to 32 bytes of lowercase ASCII letters, digits and `-`, starting with a letter; a finding's label is `area:` and the name | a fault |
| `words` | text: what the area covers, 1 to 480 bytes of UTF-8 with no control character, as kind 14's | a fault |

## 4. What the judgement adds

The file's checks join the judgement of `.temper/` (`temper-dir.md`, 8)
wherever the tree holds `areas.toml`, at its place in the judgement's
order (paths in byte order, its format first, then its lines), each fault
`FILE:LINE: why`:

1. **Its form and format** (2, 3; `temper-dir.md`, 7). A format the build
   doesn't read, or a form that doesn't read, judges nothing further.
2. **At most 16 areas,** as kind 14 holds: the seventeenth's header line,
   ``.temper/areas.toml:52: `[[areas]]`: a project holds at most 16
   areas``, and none after it judged.
3. **Each name** a name and given once, at its line:
   ``.temper/areas.toml:5: `name`: `Store` is no name: 1 to 32 lowercase
   letters, digits and `-`, from a letter``; ``.temper/areas.toml:9:
   `name`: `store` is given twice``.
4. **Each `words`** within kind 14's bounds, at its line:
   ``.temper/areas.toml:6: `words`: 1 to 480 bytes of UTF-8, with no
   control character``.
5. **Its home** (`temper-dir.md`, 6): in a repository that isn't the
   project's home, the file is a fault whatever it holds,
   ``.temper/areas.toml: a project's areas live in its home repository,
   OWNER/NAME``, or ``...: a project's areas live in its home repository,
   and it has none``, judged last, as every home fault is.

## 5. One reader, and written out

- **One reader** in `temper-protocol-temper-dir` reads the text to the
  file's areas in order, each its name, its words and its line, for every
  caller: the judgement, the project's areas in force
  (`../domain/areas.md`, 2) and the clients' reads.
- **Written out:** a project's areas' names and words write out as a file
  with no `format`, an `[[areas]]` table per area in order, `name` then
  `words`, each a TOML basic string. What is written reads back to the
  same areas, in the same order. Ask temper writes kind 14's areas out so
  where the home holds no file, to propose it as a change of the home
  (`../domain/areas.md`, 2).

## 6. Formats

- **Format 1** is the form of sections 2 and 3, the newest; the rule is
  `configuration/file-formats.md`'s, whole (`temper-dir.md`, 7).
- **Frozen fixture:** `temper/crates/temper-protocol-temper-dir/formats/areas/1/`
  holds a `.temper/areas.toml` at format 1 naming no `format`, with two
  areas, one of whose words holds a quote and a non-ASCII letter. Its
  reader's test reads it to the areas it holds, in order, pinned.

## 7. Upgrades

- **A new file:** a build before this design neither reads nor judges
  `areas.toml` (`temper-dir.md`, 1), so a file landed before the redeploy
  that carries this design changes nothing until a start of that build.
- **No setting moves:** kind 14 keeps every member, and a project whose
  home holds no file takes its areas from it as before.
- **The home's revision** keeps the file among its method's files, as
  bytes beside the others' (`../domain/forge/temper-dir.md`, 3): no
  stored layout moves.

## 8. Testing

Focused, in the reader's crate, with fuzzy where it says.

- **Every fault** of sections 2 to 4: a table of texts, each with its
  words and line; the home's fault in a tree judged as another
  repository's.
- **The fixture** of 6 reads to its pinned areas.
- **A method file:** a tree holding `areas.toml` alone holds method
  (`temper-dir.md`, 2), and its bytes are among the files the judgement
  gives the home's revision.
- **Written out and read back:** fixed cases, and fuzzy: any areas within
  kind 14's bounds write out to a text that reads back to them.

## 9. Later

- **Kind 14's names and words leave the store** once every deployment
  temper reads from carries its file (`../draft/archive/temper-dir-settings.md`,
  section 9).
