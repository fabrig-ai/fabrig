# The tools' crates

Provisional, 2026-11-15, revised 2026-12-07. The agents' tools were first split along jig's part
(milestone C6 of `../../draft/archive/gate-compile.execution.md`). This document says what each
crate holds, what crosses the cuts and where the tests go. What the tools do is `README.md`'s and
`tools.md`'s: the cuts change no behaviour or public path.

## 1. In one page

- **Five step crates** under `temper/crates/`: the tools' table and root in `temper-client-tools`;
  attention, forge and history alongside one another below it; jig's kit below all four (section 2).
- **The host owns the table and call style.** Lower pieces take the row, the table or the
  host's existing rendering interface as needed, but do not name the root (section 3).
- **Keep every library under the bound** (`tools/crates/design.md`, 2.3 and 3.1), including its
  unit tests. The forge and repository tools are one group that can build separately when the
  root's other tools change (2.3).
- **Tests of the composed tools stay with their root;** an isolated check goes to the lowest
  piece that holds what it uses (section 4).

## 2. The crates

```
temper-client-tools                  the table, limits, help and root
├── temper-client-tools-attention    attendance, decisions, offers and status
├── temper-client-tools-forge        forges, repositories and deployment lifecycle
├── temper-client-tools-history      landing history and details renderers
└── temper-client-tools-jig          the shared jig tools kit, also used by each sibling above
```

### 2.1 What each holds

Files below are relative to each crate's `src/`. A directory goes with the file of its name.

| Piece | Files |
|---|---|
| `temper-client-tools` | `lib.rs`, `root.rs`, `table.rs`, `limits.rs`, `help.rs`, `mcp.rs`, `change.rs`, `charter.rs`, `chat_files.rs`, `copy.rs`, `documents.rs`, `finding.rs`, `follow.rs`, `goal.rs`, `landing.rs`, `milestone.rs`, `push.rs`, `recovery.rs`, `role_grant.rs`, `settings.rs`, `tier.rs`, `way.rs`, and the settings translations in `generated/client_wire.rs` |
| `temper-client-tools-attention` | `amend.rs`, `attention.rs`, `decided.rs`, `dial.rs`, `finding_delivery.rs`, `finding_read.rs`, `inbox.rs`, `revision.rs`, `status.rs` |
| `temper-client-tools-forge` | `adopt.rs`, `checkpoint.rs`, `demo.rs`, `forge.rs`, `forges.rs`, `key.rs`, `making.rs`, and the `Limits` shared by these tools and the root |
| `temper-client-tools-history` | Landing history, details, refusals and search in `lib.rs` and `details.rs` |
| `temper-client-tools-jig` | `jig.rs` and `jig/`: the generic table, a call, the argv parser and help, the runner, digests and conditions, waits, rendering (text and JSON) and the settings file |

### 2.2 Its edges

- **`temper-client-tools`** names all four lower tools crates and composes their pieces.
- **`-attention`, `-forge` and `-history`** each name `-jig`, and name neither one another nor the
  root. They use the forge domain's words and values, the client wire records and skein's
  bounded encoding tools. Attention and forge drive `jig-client`; forge also uses `skein-ui`'s
  phrases. Restoring an adoption uses the inverse of the encoder in `temper-client-domain-forge`:
  the forge domain owns both translations, not the tools' root.
- **`-jig`** names no other tools crate. Its dependencies are `skein-lib`, `skein-json`,
  `skein-ui`, `jig-client`, `jig-client-protocol-wire`, `temper-settings-form` (as `settings-form`)
  and `temper-client-domain-forge` (the milestone template identity). Its overlay test names
  `temper-charter-set` as a dev-dependency.
- **All five are step crates** on the workspace lint profile, `no_std` but under test (`AGENTS.md`, 2).

### 2.3 Why there

- **jig was the first cut.** Its module already named no item above it, and temper's tools named
  the module. Of the 165 landings changing the original library's sources from 2026-10-28 to
  `fb1d45a513`, 34 changed temper's part alone without changing anything below jig's part.
  A test build compiles a library with its own tests twice; those changes could reuse jig's compiled
  library instead (`../../draft/archive/crate-graph.md`, 5.2 and 6.2).
- **Attention and history have distinct seams.** Attention holds its own steps and readouts;
  history renders typed landing and history values without running the tools' root.
- **Forge is cut at the 60,000-line bound** (`tools/crates/design.md`, 3.1). The MCP additions put
  the composed library over it. Deployment forge calls, playground start and recovery, checkpoints,
  repository making and adoption already share their states and readouts. Moving them together
  leaves room under the bound without moving tests of the composed root out of its library.
- **jig's kit stays together.** Its rendering and runner name each other, and so do the call,
  the rows and the argv parser through them. A further cut there would need another interface.

### 2.4 Their roots

- **Public paths stay.** `temper-client-tools` re-exports `jig`, `adopt` and `key` under their
  established paths. The moved `Limits`, runner owner and checkpoint wait remain at
  `root::Limits`, `root::RUNNER` and `limits::CHECKPOINT_WAIT` as well.
- **Modules keep their owners.** `temper-client-tools-jig` declares `pub mod jig`, so kit files
  still name `crate::jig`. `temper-client-tools-forge` retains the forge modules' paths inside
  its crate; the upper crate imports them for its routing. Only paths and items used across a
  cut widen to `pub`, with what their lint profile asks of them.

## 3. What crosses the cut

- **No upward call or type dependency.** The jig boundary test reads `src/jig.rs` and `src/jig/`
  and checks that every `crate::` path stays in `crate::jig`. It also refuses references to temper
  apart from the specific help words, citations and milestone names it lists.
- **The host supplies numbering and rendering.** The forge steps use the table passed by the
  caller to check calls and look up their rows. `jig::render::suggestion` binds a displayed call
  to a row in that same table. The root supplies the chosen style in the forge context and
  borrows its existing `jig::render::Parts` implementation for the step, as the attention and
  history renderers do. Sites that always printed in shell syntax still use the host's shell
  renderer. No new trait or callback crosses the cut.
- **No shared test code or back edge.** A test-only item from one library is not available in a
  dependent library. The pieces share their normal interfaces, not source files by `#[path]`
  or `include!`.

## 4. Its tests

### 4.1 Where each test goes

- **To the lowest piece that holds everything it uses** (`../domain-crates.md`, 4.1).
  Jig's kit has inline tests and its boundary, subject and overlay tests. The forge crate's
  token-file layout test exercises that crate alone. Attention and history have no test targets
  of their own; their checks drive the composed tools.
- **`temper-client-tools` keeps the tests of the composed root**, including `src/tests/jig/`
  and the forge, adoption and making flows. `fixtures::Harness` holds `root::Root`, and its
  calls use the tools' table and limits. A test file that drives that harness stays there;
  an independent check can move on its own without changing its name or assertions.

### 4.2 Fixtures

- **Jig's kit** owns its boundary test's `fixtures::sources` and its file bound.
- **`temper-client-tools`** owns the composed tools' `src/tests/fixtures.rs` and
  `src/tests/fixtures/`. The lower pieces do not share these fixtures.

### 4.3 Data and paths

- **Files read by the composed tests stay in their package**, including `src/tests/golden/`
  and `src/tests/fixtures/overlays/`. The help pages are in `temper/crates/temper-docs/help/`;
  reference settings come from `temper_docs::reference`.
- **`.config/fixture-readers.toml`** keeps `temper-client-tools`' entry. No lower piece owns a
  `src/tests/fixtures/` directory to add to that inventory.

## 5. Landing the split

Move files whole and edit only what the cut requires (`../../draft/archive/crate-graph.md`, 5.3),
so git's rename detection carries other changes to the moved files. Register a new crate in the
workspace and in the `temper` binary's dependency closure, under
`tests/boundary/tests/repository/binaries.rs`. Keep the size and shared-test-code checks as they
stand (`tools/crates/design.md`, 3.1 and 3.2); no tools crate needs a size exception.

## 6. The readers

`temper-client-tools` remains the entry point for callers that need the tools' root, table, help,
limits, keys or composed tests. A reader that needs only one lower piece should name it directly
if it does not otherwise reach the upper crate, as `../domain-crates.md`, 6 has it. The shell's
callers and the reference-settings fixtures keep their existing paths.

## 7. Later and open questions

- **Later: the tools' tests in jig's part.** `src/tests/jig/` drives the kit through temper's
  root and table. Moving more of it down needs a harness of the runner and jig's rows alone,
  without changing what the tests check.
- **Later: extraction into jig** (`README.md`, section 11) is jig's part moved to jig's tree once
  it no longer names `temper-settings-form` or temper's milestone identity.
- **The build figure** (`../../draft/archive/gate-compile.md`, 8) says which units the cuts let
  landings reuse.
