# The repository step

Provisional, 2026-11-29. The one program that checks the repository's own rules over the real repository, written from `temper/docs/design/draft/own-files.md`, 3.1, 4 and 5, its first milestone's first goal (`temper/docs/design/draft/own-files.execution.md`, 1.1), with the milestone's choice of 2026-11-29 that `tools/tiers/one-process` runs it, charged to no budget layer, so that the gate's runner, outside this repository, changes nothing.

## 1. In one page

- **One program:** fabrig-boundary's test program `repository`, binary id `fabrig-boundary::repository`, checks the real repository whole: fabrig-boundary's own rules, jig's tree checks, temper's client prefix, the journeys tool's committed journeys and QA setups, hearth's decoder sweep inventory, smith's design references, and the guard (sections 2 to 4).
- **Its rules on fixtures:** each check's rule is tested on small fixtures inside the package that owns it, selected as any package's tests are. Only the step reads the real tree.
- **Where it runs:** with the focused suite, wherever one-process's selection holds fabrig-boundary, so on every gate and every close check that selects packages (section 5).
- **What it costs:** what these checks cost today, charged to no budget layer and printed on a line of its own in the run's summary (section 5).
- **The guard** counts each package's reads outside its directory that code can see, keeps the counts in one file, and refuses a change that moves one (section 4).

## 2. The program

- **Its layout:** `tests/boundary/tests/repository/main.rs` and one module beside it for each family of checks. A family of fabrig-boundary's is named for the file that holds its rule's fixture tests, `tests/boundary/tests/FAMILY.rs`. A family that joined from another package is named for that package: `jig`, `temper`, `journeys`, `hearth`, `smith`. The guard's family is `reads`.
- **Its tests:** each test checks one rule over the real repository, its root the workspace's (`skein_scratch::paths::workspace()`). It keeps the name of the test it was, below its family's module: `outward::no_file_names_the_lab`. A failure is keyed `test fabrig-boundary::repository FAMILY::NAME`, as any test's is. Each test keeps every assertion of the test it was, and reports every breach that test reported.
- **The rule and the check:** a rule's code lives in its owning package's library, where both its fixture tests and the step can call it. A check of the real tree runs only in the step. A family whose rule has no fixture test today (configuration, the journey walk, the profiles, the lints, the merge list) moves into the step whole and keeps no other test.
- **What it may read:** the whole repository, since it is the repository's check: the exception of `temper/docs/design/draft/own-files.md`, 2 and 5. The guard counts nothing of fabrig-boundary (section 4).
- **History:** three of its tests compare with the landing's base, `client_layouts::client_versions_are_frozen`, `formats::released_format_fixtures_are_frozen` and `host_tools::host_tool_contract_history_is_kept`. The gate gives that base in `CI_GATE_LANDING_BASE` (`tools/pre-pr/design.md`, 1). The close leaves the three out by name, as `tools/pre-pr/workspace.py`'s `LANDED_CASES` lists them, since a close's checkout need not hold that history. Their fixture tests run everywhere.

## 3. What joins it

- **jig's tree checks:** jig-boundary's checks of `jig/` and of the root `Cargo.toml` (the crate graph, the kits, the vocabulary, the attributes and the accounts and tools manifests) are functions of `jig_boundary::repository`, each `pub fn NAME(root: &Path)`. `root` is the repository's root. Each asserts what its test asserted, reading under `root` at run time what it embedded or found from its working directory. The step's `jig` module runs each as a test of the same name, below the module the test was in. jig-boundary keeps its fixture tests, a fixture test of the tools manifest's two rules among them. `jig_boundary::manifest::manifests` and `jig_boundary::client_names::breaches` stay as they are.
- **temper's client prefix:** temper-client-world's scan of temper's manifests is the step's `temper::client_crates_carry_the_client_prefix`. It calls `jig_boundary::client_names::breaches` over `temper/`, with temper's exceptions and their reasons. The rule's fixture tests are jig-boundary's.
- **The journeys tool's committed files:** temper-client-journeys-tool's checks of the committed journeys (each surface's overlay is empty, and every walk has its description) and of QA's setups (the committed recipes, the recipe block of `temper/docs/design/testing/qa/setups.md`, and the B0 and B1 forge fixtures the widget and B1 plans compare with) are functions of `temper_client_journeys_tool::repository`, each `pub fn NAME(root: &Path)`. The step's `journeys` module runs each. The tool keeps its fixture tests, and its tests that print journeys keep their place.
- **hearth's decoder sweep inventory:** the inventory's table, its domain references and its four rules live in fabrig-boundary's library, tested on a scratch hearth tree in fabrig-boundary. The step's `hearth` module runs them over `hearth/`, by their names. hearth-render-world keeps none of it. Linking hearth-render-world into the step would build hearth's render world in every check that runs the step, and would make a package outside hearth name it (`AGENTS.md`, 1).
- **smith's design references:** the step's `smith` module compares smith's code with the design text that states it, and smith's benchmark manifests with the design sections they guard. Its tests:
  - `refusal_names_match_the_design_and_are_disjoint_from_skein`, smith-protocol-llm's test as it was: the names in the table of `smith/docs/design/protocol/llm.md`, section 6 are `smith_protocol_llm::Refusal`'s, in its order, each nonempty, lowercase, within skein-llm's cause bound, unique and no skein refusal's name.
  - `older_store_words_match_all_three_shell_contract_blockquotes_verbatim`, smith-local-protocol's test as it was: the three blockquotes of `smith/docs/design/shell/settings.md`, section 1.3 are, in order, the older-chat words smith-local-protocol renders, through its public API.
  - `authored_guards_name_design_sections`: every guard of every task manifest under `smith/benchmarks/tasks/` names a design file under `smith/docs/design/` and a numbered heading in it, as smith-bench's check reads a guard (`smith/docs/design/benchmarks/README.md`, section 13). That rule is fabrig-boundary's library's, tested on a scratch tree in fabrig-boundary, beside smith-bench's check command, which applies it for an author. Linking smith-bench into the step would build the harness and the product's local shell in every check that runs the step.

  The step depends on smith-protocol-llm, which its journeys tool already builds, and on smith-local-protocol. `.config/gate/read-by-tests.txt` declares `smith/docs/design/**`, so that a change to smith's design runs the step, as `temper/docs/design/testing/qa/setups.md` does.

## 4. The guard

The step's `reads` family holds the line of `temper/docs/design/draft/own-files.md`, 5, where code can see it.

- **What it counts.** Each read below whose path resolves outside the directory of the package that makes it is counted against that package.
  - **Embeds:** `include_str!`, `include_bytes!` and `include!`, with a string literal argument resolved from the source file's directory, or `concat!(env!("CARGO_MANIFEST_DIR"), LITERAL, ...)` resolved from the package's directory. `include!(concat!(env!("OUT_DIR"), ...))` is build output, and is not counted.
  - **Manifest paths:** `[lib]`, `[[bin]]`, `[[test]]`, `[[bench]]` and `[[example]]` `path`, and `[package]` `build`, `readme` and `license-file`, an inherited one resolved from the root's `[workspace.package]`. A dependency's `path` is not counted.
  - **Run-time paths built from `CARGO_MANIFEST_DIR`:** `concat!(env!("CARGO_MANIFEST_DIR"), LITERAL, ...)` anywhere else, and `env!("CARGO_MANIFEST_DIR")` through `Path::new` or `PathBuf::from` followed by a chain of `.join(LITERAL)` and `.parent()` calls, `.parent()` standing for `..`. An `.unwrap()`, an `.expect(...)` or a conversion between `Path` and `PathBuf` in the chain is skipped. The chain ends at any other call or argument, and the path it built up to there is the read's.
- **Where it looks:** every tracked Rust source and every member's manifest. A site in a comment, or inside a string literal, is no read. One in a macro's body is. Escapes and raw strings are decoded, and a path is normalized by its `.` and `..` segments alone, with no symlink followed.
- **Whose read it is:** the package whose directory, the one holding its `Cargo.toml`, most closely holds the file. A Rust file outside every package is counted on its own, under its path, and every read in it counts, since no package owns it (`temper/docs/design/draft/own-files.md`, 2). fabrig-boundary is never counted, and has no line.
- **The counts file:** `tests/boundary/reads-outside.txt`. It has `#` comment lines, then one line `KEY COUNT` for each package, or loose file, with a count above zero, sorted by key. `KEY` is a package's name or a loose file's path. A package with no line has none.
- **The verdict:** each key's count must equal its line.
  - **Above its line, or with no line,** it is refused with `reads outside: KEY: COUNT, recorded RECORDED (tests/boundary/reads-outside.txt)`, then one line `FILE:LINE: PATH` for each of its reads, so the new one is named among them.
  - **Below its line,** it is refused with `reads outside: KEY fell to COUNT from RECORDED: write "KEY COUNT" in tests/boundary/reads-outside.txt`, or `remove its line` at zero. The file then holds the counts as they stand, so a count can only fall. A count that fell and stayed unwritten would let a later change raise it again unseen, since nobody reads a passing test's output.
  - **A line with no reads behind it,** a key that is no package and no tracked file, or a malformed or unsorted line, is refused, naming the line.
- **What it can't see:** a path built at run time from parts the code doesn't spell, a walk of a tree, or a `#[path]` module. Those stay the reviewer's, with the survey's list of them (`temper/docs/design/draft/own-files.md`, 10).

## 5. Where it runs, and what it costs

- **One-process runs it** with the focused profile, beside the suite's test programs, wherever the run's selection holds fabrig-boundary and its layers hold the repository's checks: a run of the whole workspace, or one naming fabrig-boundary. The fuzzy profile selects none of its tests. The ordinary delivery check builds nothing, and doesn't run it.
- **A selection of its own,** whatever packages a check selects, since no package depends on it:
  - **The close** adds the step's program alone to every selection holding a code input that belongs to a package, or an input every package builds with: fabrig-boundary with its `repository` target, less the three tests of section 2's history, adding no dependents (`tools/pre-pr/design.md`, 1 and 3). fabrig-boundary's other test programs, its rules' fixture tests, run where the change selects fabrig-boundary as any package is selected.
  - **The gate** adds `-p fabrig-boundary` to every selection (`.config/gate/README.md`, item 4).
  - **No list adds other packages:** a package reads only its own files and what the packages it depends on export, so the packages a change reaches are the ones it can break, and the step is the one check that reads the whole repository (`temper/docs/design/draft/own-files.md`, 2 and 6). A read across packages that remains is the guard's to count and bring down (section 4), never a list's to select.
- **It runs whole:** every test of it runs wherever it runs, but for a caller's filter naming tests, such as the gate's rerun of failed ones. A failure fails the run's verdict, as any test's does.
- **Its wall is today's.** One-process spreads its tests over lanes by their kept times, as it spreads any long binary (`tools/tiers/design.md`, 11.4), so the step takes about as long as its longest share.
- **Charged to no layer:** its binary is placed in none (`tools/tiers/layers.md`, 4; `tools/tiers/budgets.md`, 3). Its processes sum into no layer's, tree's, suite's or ledger's figure, nor into main's published counts. Its tests are held to no reference and run alone at no gate. The summary gives its CPU, instructions and wall on a line of its own (`tools/tiers/budgets.md`, 4), so that its cost stays in sight.

## 6. Later

- A rule that has no fixture test (configuration, the journey walk, the profiles, the lints, the merge list) gets one, so that the step's run is not its only test.
- `#[path]` modules that leave their package (`temper/docs/design/draft/own-files.md`, 3.4) could join the guard's count.
- The step's test program depends on temper-client-journeys-tool, so building fabrig-boundary's tests builds the tool too. The tool's recipe reader in a smaller crate would lighten that build.
