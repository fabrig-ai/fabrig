# temper's command lines

## Purpose

How temper's binaries meet the people, scripts and processes that run
them: which binaries there are, how each reads its arguments and
environment, what it prints and how it exits, and the reference
documents generated from it. It applies the repository's convention,
[`skein/docs/foundation/cli.md`](../../../../skein/docs/foundation/cli.md),
to temper, on `skein-shell`'s table.

## Ideas

- **Five binaries,** each for one kind of runner:
  - `temper`, the person's client: the TUI on an engine, or in front of a
    box (`temper box`), and the line client's tools (`ctl`, internal);
  - `temper-box`, the whole product on one machine, for trying temper and
    for one person's development;
  - `temper-engine`, `temper-worker` and `temper-agent`, a deployment at
    scale, each on its own host; the agent is started by its worker for
    each run and never by a person, so all its modes are internal.
- **A binary is a package** under `temper/bin/`, whose `main.rs` installs
  fail-stop and calls its shell crate's `main` with `temper-version`'s
  build identity. Everything else lives in that crate.
- **One table per binary,** a `skein_shell::Table` in its shell crate,
  declares every command, flag and variable the binary reads or sets
  under `TEMPER_`, each public or internal. Help, `COMMAND --help`, the
  page `commands` and the reference documents are rendered from it.
- **The capture:** each shell crate reads the process once (argv's first
  word, the arguments, the environment, the working directory, and for
  the client its own executable's path) and hands what it holds down;
  every lookup names a declared `Variable`.
- **The reach:** `Table::reach` answers help, the version, a command's
  page, a command with its remaining arguments, or no command; the crate
  matches the command and runs it.
- **Shared rows:** a command two binaries offer is one constant both
  tables hold, run by the same code under each binary's name: the
  forge's commands, `versions`, `upgrade`, `checkpoint` and `restore`
  from the engine's crate, `config upgrade` from the service's shell,
  `program-login` from the worker's, the agent's delegated modes from
  the agent's, `help` and `ctl` from `temper-shell`.
- **Pre-table modes are rows:** fake git and the Claude Code launcher
  (reached by the name the binary runs as), smith's relay, smith's
  program child and the model list are rows that match before the
  others; each keeps its delegated program's grammar and exits.
- **The test set:** the `TEMPER_TEST_*` variables temper's tests,
  harnesses, tools and scripts read, declared in `temper-test-env`'s
  table and read only through that crate.

## Invariants

- A `main.rs` is at most 30 lines; only the binaries' packages link
  `temper-version`, so a new commit relinks binaries and rebuilds no
  crate. A table's own version and commit are empty: `--version` prints
  the identity `main` was handed.
- No Cargo features: a binary links exactly its package's dependencies.
- Only a shell crate's capture, a build script and `temper-test-env`
  read the process's arguments or environment, each under one scoped
  `expect`.
- Exits: 0 done, 1 failed, 2 refused its arguments; a delegated grammar
  keeps its program's.
- A variable's name says its set: `TEMPER_X` public, `TEMPER_INTERNAL_X`
  internal, `TEMPER_TEST_X` test. Empty is unset. A flag wins over its
  twin; only the three directories have twins.
- Each binary's `<binary>-args.md` and `<binary>-env.md`, and the test
  set's `test-env.md`, sit under their crate's `reference/`, are checked
  byte for byte there, and change in the same commit as their table.
- Tests that run a binary live in its package's `tests/`; a table's rows
  belong in its crate's unit tests, without a process.

## Edges

- **skein:** `skein-shell`'s table, reach and rendering; the convention
  and its checks (`tests/boundary/tests/repository/cli.rs` and
  `cli_names.rs`), whose exceptions only shrink. The box's executable
  also answers skein's reach helper before anything else runs.
- **smith:** the agent's relay and program child are smith's, read the
  process themselves, and keep smith's names (`SMITH_MCP_SECRET`) until
  smith's round.
- **The help pages:** `temper-docs` serves `help NAME`, `help pages` and
  `help --search` in every binary.
- **Protocol and client:** what each command does (a deployment's
  shapes, setup, the box's front, `temper box`'s finding and fetching of
  `temper-box`) is theirs: [protocol](../protocol/README.md),
  [client](../client/README.md). This area owns only how a command is
  reached, refused and documented.
- **Testing:** [testing](../testing/README.md) owns the tiers that set
  the test set's variables.

## Decisions

- `temper` is the client and the whole product is `temper-box`: the TUI
  is `temper`'s alone, so the box links no TUI and has no `--no-tui`.
- `ctl` stays internal, in both `temper` and `temper-box`, until the
  user makes it public.
- Generated documents live in each table's crate, not under
  `docs/design/`, so a package reads only its own files; no common
  environment page: each binary's lists every variable it reads.
- Twins only for what holds across a session (the directories); an
  invocation's choice (`--echo`, the fakes' settings) is a flag alone.
- `temper box` fetches `temper-box` in a child of its own executable
  (`internal fetch-box`) so the TUI draws while it runs.
- `TEMPER_INTERNAL_BUNDLE=none` stays for development builds' speed;
  without it a plain build still builds everything.

## In the code

- Packages: `temper/bin/temper`, `temper-box`, `temper-engine`,
  `temper-worker`, `temper-agent`, and the tools' beside them.
- Shell crates and tables: `temper-client-shell` (`CLIENT`),
  `temper-box-shell` (`TABLE`), `temper-engine-shell` (`ENGINE`),
  `temper-worker-shell` (`WORKER`), `temper-agent-shell` (`AGENT`).
  `temper-client-shell-cli` runs `ctl`.
- `temper-shell`: `table` (help's words, argument refusals, the page
  `commands`), `environment` (variables several crates read),
  `directories` (the three directories and their twins).
- `temper-version`: the build identity; `temper/testing/temper-test-env`:
  the test set.

## Contracts

- [`surface.md`](surface.md): what temper's command lines publish beyond
  their generated reference documents.
- The generated reference documents, under each shell crate's
  `reference/`, and `temper/testing/temper-test-env/reference/test-env.md`.

## Open questions

- What was asked and isn't built, and the questions left for the user:
  [`unbuilt.md`](unbuilt.md).
