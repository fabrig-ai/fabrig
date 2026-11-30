# Contracts: jig's tests read only their own packages' files

The shapes the changes of jig's goal in the second milestone of `temper/docs/design/draft/own-files.md` share while the goal runs (`temper/docs/design/draft/own-files.execution.md`, 1.2; `temper/docs/design/draft/design-economy.md`, 4.3). No lasting document cites it, and the goal's last change deletes it with its status.

## 1. The drift helper

`skein-codegen`'s public module `drift`, ordinary Rust like the rest of `skein/testing/skein-codegen`, takes jig's two drift helpers whole, each keeping its behaviour and words:

- **`pub fn check_text(path: &Path, text: &str, write: bool, again: &str)`,** today's `jig/testing/codec-drift.rs`: with `write`, it creates the file's directory and writes `text`; otherwise it reads the file and asserts it equals `text`. A file it can't read panics with its path, the error and `again`; a difference fails with its path and `again`.
- **`pub fn entries(directory: &Path) -> BTreeSet<PathBuf>`,** today's `entries` in `jig/tests/codec-families.rs`: the directory's entries as full paths, empty when the directory is missing, and a panic naming the directory on any other error.

## 2. A crate's drift test

Each package under `jig/` that holds a file under `src/generated/` checks its own, and no other package reads them (`skein/docs/design/data/codec/golden.md`, 1; `jig/docs/design/protocol/components.md`, 1):

- **Where:** a module `drift` of the library's own tests where the library has them; otherwise, for a library that sets `test = false`, a module `drift` of an integration test binary the package already has, or else an integration test `tests/drift.rs`, the library keeping `test = false`, as `skein/crates/skein-oauth-codec/tests/drift.rs` has it. A new test binary takes its line in `tools/tiers/layers.toml`, in layer `step`, as `skein-oauth-codec::drift` has.
- **What it checks,** every assertion the shared checks made of the package's files, nothing fewer:
  - each records file it holds, from the schema text in its own `schema/`, through `skein_codegen::generate`;
  - for each records module whose bounds were checked, its bounds file, `bounds/<stem>.bounds` in its own directory, from the module's `DECLARATIONS` and `CEILINGS` through `skein_codegen::bounds_text`, `<stem>` the generated file's;
  - each translation it holds, `src/generated/<module>.rs`, from its own `schema/<module>.maps` and the schema's text exported by the crate that keeps it, through `skein_codegen::translate`;
  - its `src/generated/` holds exactly those files (`drift::entries`).
- **Its directory** is `skein_scratch::paths::package()`.
- **Writing:** with `SKEIN_CODEGEN_WRITE=1` it writes each file instead (`drift::check_text`), and each failure's `again` names the command that does so for this package's test: `run SKEIN_CODEGEN_WRITE=1 cargo nextest run -p PACKAGE` and its target (`--lib`, or `--test drift`) and `-E 'test(=NAME)'`.
- **Its name:** `generated_code_has_no_drift`, below its module `drift`, or at the root of `tests/drift.rs`. A package whose files come from two schemas keeps one test.
