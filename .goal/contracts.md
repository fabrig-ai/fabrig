# S2's contracts

Shapes this goal's changes share while it runs, binding as the design is
(`temper/docs/design/draft/design-economy.md`, 4.3). Gone once the goal
lands; the code holds them then.

## 1. The areas reader, `temper-protocol-temper-dir`

Made by the change "Read and judge .temper/areas.toml"; read by "Areas
from the home's file" and "Show and propose file-held areas".

- `pub const AREAS_TOML: &[u8] = b".temper/areas.toml";`
- `pub fn read_areas(bytes: &[u8]) -> Result<AreasFile, Box<[Fault]>>`:
  the form of `temper/docs/design/protocol/areas-file.md`, 2 and 3, and
  its checks 2 to 4 of section 4 (count, names, words); `Fault` the
  crate's own fault type, as `read_ci` returns.
- `pub struct AreasFile { pub areas: Box<[FileArea]> }`, in the file's
  order.
- `pub struct FileArea { pub name: Box<[u8]>, pub words: Box<[u8]>, pub line: u32 }`,
  `line` its `[[areas]]` header's, from 1; 0 where written out.
- `pub fn write_areas(file: &AreasFile) -> Box<[u8]>`: section 5's form;
  `read_areas(&write_areas(f))` gives `f`'s names and words in order.
- All four re-exported from the crate's root, as `read_ci` and `write_ci`
  are. A home revision's `files` holds the file's bytes at path
  `.temper/areas.toml` once the judgement takes it as a method file.

## 2. The client wire, `temper-client-protocol-wire/schema/client-wire-v1.schema`

Made by "Areas from the home's file" (2.1) and by "The project's combine
from ways.toml" (2.2); read by "Show and propose file-held areas".

### 2.1 The findings document

- `record AreaRow { name: text 32 words: text 480 owner: option AreaOwner holder: option Holder }`:
  `owner` none for a file's area kind 14 owns none of.
- `versioned record Findings` gains, last, `areas_from: option FileRevision = none`:
  the home's revision number and commit whose `.temper/areas.toml` gives
  the areas; none where they are kind 14's.

### 2.2 The setting answer

- `record HeldAreas { home: text 256 revision: FileRevision names: list 16 text 32 }`
- `record HeldCombine { home: text 256 revision: FileRevision main: SettingsCombine other: SettingsCombine }`
- `home` is the home repository's name as the inventory names it, the
  `OWNER/NAME` a `RepositoryFile`'s `name` gives, so a client writes the
  lines' `HOME` from the answer alone (revised 2026-11-30, on change
  27437's question).
- `versioned record SettingAnswer` gains, last, `areas_from: option HeldAreas = none`
  and `combine_from: option HeldCombine = none`, in that order. Both
  fields are added by "The project's combine from ways.toml"; it fills
  `combine_from` alone, and "Show and propose file-held areas" fills
  `areas_from`.
- Each is filled only on a read of the newest value of its kind (14,
  4), never on a revision's read
  (`temper/docs/design/client/forge/records.md`, *A project's ways*).

## 3. The project's areas in force

Made by "Areas from the home's file", read by "Show and propose
file-held areas": one function of the forge's that gives a project's
areas in force (`temper/docs/design/domain/areas.md`, section 2) with
their source, the home's revision number and commit where they are the
file's, for every reader: filing, handing, the owner rule, the findings
document, and the settings answer's `areas_from`. Its name and module
are the implementer's; the later change reuses it and computes no second
copy.
