# The repository step: the goal's contracts

What the changes that build `tools/repository-step/design.md` share while they run side by side, and no lasting document keeps. The goal's last change deletes this file and its status.

## 1. The layout the first change lays down

So that no two changes add the same lines, the first change ("Lay out the repository step") declares every module, and each later change fills only its own files.

- **The step:** `tests/boundary/tests/repository/main.rs`, its module doc citing `tools/repository-step/design.md`, 2, with a `mod FAMILY;` line for each of these 31 families. Each `tests/boundary/tests/repository/FAMILY.rs` holds only a one-line module doc until its change fills it: `binaries`, `check_counts`, `cli`, `cli_names`, `client_layouts`, `codec_arrays`, `codec_impls`, `codecs`, `configuration`, `direction`, `fail_stop`, `features`, `fixture_paths`, `formats`, `generated_tests`, `host_tools`, `journey_walk`, `layers`, `lints`, `merge_codecs`, `outward`, `profiles`, `schema_texts`, `shared_test_code`, `sizes`, `skein_worlds`, `jig`, `temper`, `journeys`, `hearth`, `reads`.
- **The library:** `tests/boundary/src/lib.rs` gains a `pub mod MODULE;` line for each of these 23 modules, each `tests/boundary/src/MODULE.rs` holding only a one-line module doc until its change fills it: `binaries`, `check_counts`, `cli`, `cli_names`, `client_layouts`, `codec_arrays`, `codec_impls`, `codecs`, `direction`, `fail_stop`, `features`, `fixture_paths`, `formats`, `generated_tests`, `host_tools`, `layers`, `outward`, `schema_texts`, `shared_test_code`, `sizes`, `skein_worlds`, `decoders`, `reads`. A change that leaves one of its modules empty deletes the file and its line.
- **The manifest:** `tests/boundary/Cargo.toml`'s `[dependencies]` gain `aho-corasick`, `skein-codec`, `skein-codegen`, `skein-scratch`, `skein-shell` and `toml`, moved from `[dev-dependencies]`. `[dev-dependencies]` gains `jig-boundary` and `temper-client-journeys-tool`. A later change that needs another dependency adds it.

## 2. Who fills what

| Change | Step modules | Library modules | Fixture tests |
|---|---|---|---|
| Move manifest checks to step | `binaries`, `cli`, `cli_names`, `configuration`, `direction`, `fail_stop`, `features`, `journey_walk` | `binaries`, `cli`, `cli_names`, `direction`, `fail_stop`, `features` | the families' `tests/boundary/tests/FAMILY.rs` |
| Move source scans to the step | `check_counts`, `codec_arrays`, `codec_impls`, `codecs`, `fixture_paths`, `generated_tests`, `schema_texts`, `shared_test_code`, `sizes`, `skein_worlds` | the same ten | the same files |
| Move tool checks to the step | `client_layouts`, `formats`, `host_tools`, `layers`, `lints`, `merge_codecs`, `outward`, `profiles` | `client_layouts`, `formats`, `host_tools`, `layers`, `outward` | the same files |
| Run jig's tree checks in step | `jig`, `temper` | none | jig-boundary's own |
| Run journeys checks in step | `journeys` | none | temper-client-journeys-tool's own |
| Move hearth's sweep inventory | `hearth` | `decoders` | `tests/boundary/tests/decoders.rs`, new |
| Count reads outside packages | `reads` | `reads` | `tests/boundary/tests/reads.rs`, new |

A family whose rule has no fixture test (`configuration`, `journey_walk`, `lints`, `merge_codecs`, `profiles`) moves into its step module whole, and its `tests/boundary/tests/FAMILY.rs` goes.

## 3. The functions other packages export

- **`jig_boundary::repository`** and **`temper_client_journeys_tool::repository`:** a public module of the package's library, outside `cfg(test)`, with one `pub fn NAME(root: &Path)` for each test it takes over, `NAME` that test's name. `root` is the repository's root, the directory holding the root `Cargo.toml`. Each panics with its test's assertion message where its test failed. Submodules may mirror the modules the tests were in. The step's module calls each from a `#[test] fn NAME()` of the same name, passing `skein_scratch::paths::workspace()`.

## 4. The keys other code names

- **The outward check's key**, which `tools/pre-pr/pre_pr.py` gives the text check's refusal and matches against the goal's reds: `('fabrig-boundary::repository', 'outward::no_file_names_the_lab')`, written `test fabrig-boundary::repository outward::no_file_names_the_lab`.
- **`tools/pre-pr/workspace.py`'s `LANDED_CASES`:** `{'repository': ('client_layouts::client_versions_are_frozen', 'formats::released_format_fixtures_are_frozen', 'host_tools::host_tool_contract_history_is_kept')}`, keyed by the step's target name, as its readers take a binary's (`workspace_filter`, and `close_measurements` in `tools/pre-pr/pre_pr.py`).
- **The counts file:** `tests/boundary/reads-outside.txt` (`tools/repository-step/design.md`, 4).
