# The command line

Provisional, 2026-11-09. How the repository's binaries meet the people
and the programs that run them: their environment variables, their
arguments, and how they're built. It is the repository's convention
beside the programming model, for every tree. Where a tree doesn't
follow it yet, a check's exception says so, and its exceptions only
shrink (section 9). The reasons are the user's, of 2026-11-08
(`temper/docs/design/draft/cli.notes.md`). skein's mechanism for it is
`skein-shell`'s table (`../design/runtime/shell-table.md`, 1).

## 1. In one page

- **One layout:** each binary is a package of its own at
  `<tree>/bin/<binary>/`. Its `main.rs`, at most 30 lines, calls into a
  crate, and its logic lives under `<tree>/crates/` (section 2).
- **No Cargo features:** `cargo build` at the root builds everything,
  and a binary links exactly its package's dependencies, whatever is
  built beside it. What a feature chose becomes a crate, a runtime
  setting or a fixtures crate. External crates' features are chosen
  once, at the root, so every build of a context compiles each external
  crate alike, whatever it selects (section 3).
- **Three sets:** public (stable, advertised by help), internal (hidden,
  may change without notice) and test (read by tests alone). A
  variable's name says its set; a command's or a flag's set is in its
  binary's table, and its name doesn't change with it (sections 4 and
  5).
- **One table per binary** declares every command, flag and environment
  variable it reads. Help and the reference documents are rendered from
  it, and code reads the process's arguments and environment only
  through it (section 6).
- **One help:** `-h`, `--help` and `help` print the same page of public
  commands, flags and variables, in the same format for every binary
  (section 7).
- **The reference:** each binary's `<binary>-args.md` and
  `<binary>-env.md`, in its table's crate, under `reference/`,
  generated from the table and checked against it there (section 8).
- **Checked by code:** the layout, `main.rs`'s size, no features,
  environment access, declared names, the generated documents and help
  (section 9).

## 2. Binaries

- **A binary is a package of its own** at `<tree>/bin/<binary>/`:
  - a `Cargo.toml` naming the package as the binary;
  - one binary target, at `main.rs` beside it;
  - no library.

  A library crate holding the name is renamed.
- **`main.rs` is plumbing, at most 30 lines:** it installs fail-stop
  (`programming-model.md`, 2) and calls one function of one crate under
  `<tree>/crates/`, which holds the binary's table and everything it
  does. With fail-stop, argument capture and error mapping in that
  crate, a `main.rs` is under 10 lines. 30 leaves room for a module
  comment and imports, not for logic.
- **Every binary follows this,** a product, a tool or a fixture. A
  tool's or a fixture's commands and variables are internal or test.
  A fuzz target alone doesn't: it is a one-line `[[bin]]` under its
  world's `fuzz/targets/`, linked with libFuzzer's `main`, with no
  table, no arguments and no variables of its own
  (`testing-strategy.md`, 6). Section 9 names each.
- **A binary's package's dependencies decide what it links,** and
  nothing else does (section 3).

## 3. No Cargo features

- **No workspace crate declares `[features]`.** No dependency on a
  workspace crate is `optional`, or sets `default-features` or
  `features`. An external crate's features are chosen once, in the
  root's `[workspace.dependencies]`, as the last bullets of this
  section say.
- **`cargo build` at the root builds every member,** and once no tree
  has features left, each binary is the same, built alone or with the
  rest.
- **What a feature did goes to one of three places:**
  - **a crate,** when it chose code a binary links or doesn't: the
    binary that needs it depends on it;
  - **a runtime setting, internal,** when it switched code every build
    has;
  - **a fixtures crate beside the crate,** when it exposed fixtures to
    other crates' tests, which depend on it.
- **A fixtures crate** is the package `<crate>-fixtures`, in its tree's
  `testing/`, and holds what other crates' tests, the crate's own
  integration tests among them, read of the crate's fixtures. It is
  built on the crate's public items. Where a fixture needs what the
  crate keeps private, the crate makes public the least that serves,
  in every build, named for what it gives rather than for tests. A
  fixture no test outside the crate reads needs no fixtures crate, and
  one only re-exporting another crate's leaves its readers to take
  that crate's.
- **A crate's own step tests keep their fixtures:** step tests that
  read a crate depending on their own build their crate twice, so its
  types differ between the two. They keep, under `#[cfg(test)]`, the
  fixtures they read, and a fixture both they and other crates' tests
  read is held in each: the crate's copy for its step tests, the
  fixtures crate's for the rest.
- **A whole `Limits` literal is a fixture's,** so a fixtures crate's
  copies of one aren't old forms: smith's count of whole `Limits`
  literals (`full_limits`, `smith/scripts/old_forms.py`) skips
  `smith/testing/`, where only fixtures crates live, and counts the
  crate's own `#[cfg(test)]` copy where the crate keeps it. A count
  every fixtures change raised in step would only conflict on its one
  line (the user, 2026-11-12).
- **A test's fake program** that a package's tests run is the fake's
  package's own binary, found where the build puts it beside the
  binary under test; the package under test takes the fake's crate as
  a dev-dependency alone. A run that hasn't built it fails, naming the
  build that makes it.
- **No other switch chooses what's built:** no custom `--cfg` and no
  `RUSTFLAGS` in the repository. The one exception is development
  speed: a declared internal variable may leave out a step of a build
  that nothing else needs, as temper's leaves out the browser's bundle.
  A build without it builds everything.
- **Size:** a feature that becomes a crate leaves a binary linking what
  it linked, so most change nothing. One that becomes a runtime setting
  compiles its code into every build: the change that removes such a
  feature reports each binary's size before and after.

External crates still have features. A build that selects fewer
packages would compile one with fewer features, and with it every crate
above, under compiler-cache keys that no other build asks for
(`temper/docs/design/draft/archive/crate-graph.md`, 2 and 3). So:

- **Every build of one context compiles each external crate with one
  feature set,** whatever packages it selects: `cargo build`,
  `cargo test`, `cargo clippy` and `cargo nextest run`, with `-p` of any
  packages or `--workspace`. A context is a platform and a mode. The
  platforms are the native targets, `wasm32-unknown-unknown`, and the
  host, for build scripts and procedural macros. The modes are with the
  dev-dependencies (tests, `clippy --all-targets`, nextest) and without
  (libraries and binaries alone).
- **A member inherits every external crate:** it names one only as
  `NAME.workspace = true`, in every dependency table, choosing nothing:
  no version, and no `features`, `default-features` or `optional`.
- **The root's entry carries the union:** each external entry in
  `[workspace.dependencies]` asks for every feature that its crate
  resolves to, with the dev-dependencies, in each context where a member
  names the entry, the crate's occurrences for the host included. So the
  entry says what every build compiles, and the two modes agree on every
  crate a member names.
- **A platform's own entry:** where a platform needs a crate otherwise,
  the root names the crate a second time, and a member names each entry
  only where its platform's builds see it, in a
  `[target.'cfg(...)'.*]` table whose condition holds on no other
  platform. The one pair is rustls's: `rustls`, without `std`, for
  `wasm32-unknown-unknown`, whose clock that `std` needs; and
  `rustls-std`, with it, for the native targets
  (`skein/docs/design/net/tls.md`, 4). Cargo refuses one package under
  two names in one crate, whatever their conditions, so a crate built
  for both platforms names the wasm32 entry in its wasm32 table and, in
  its native one, a bridge crate of ours that names the native entry
  there and re-exports it: `skein-tls` names `skein-rustls-std`.
- **Cargo's unification covers the crates below ours,** which no
  manifest of ours names. The repository's `.cargo/config.toml` sets
  `[unstable] feature-unification = true` and `[resolver]
  feature-unification = "workspace"`, on the pinned nightly
  (`programming-model.md`, 10.1). Every build then resolves each
  external crate as if it selected every member. Cargo unifies within a
  context, not across contexts: the host's resolution stays apart from
  the target's, and a build without the dev-dependencies leaves out
  their features. So the two modes still differ below a dev-dependency
  that adds a feature further down. Landings build with the
  dev-dependencies, so that mode's keys are the ones their builds share.
- **The browser bundle's nested build keeps its own selection,** with
  `CARGO_RESOLVER_FEATURE_UNIFICATION=selected`
  (`temper/docs/design/client/web/bundle.md`, 1). It always selects
  the same packages, so it is a context of its own, and stable. A union
  over every member would give its module features that no package it
  builds asks for.
- **Both layers hold:** the root's entries hold for every crate a
  manifest names, with or without the settings, and keep the root the
  one place features are chosen. The settings add the crates below.

## 4. Three sets

| Set | For | Help | Reference | Changes |
|---|---|---|---|---|
| Public | people and their scripts | listed | its binary's documents, first | as the design changes: compatible once a tree's releases are |
| Internal | the binaries' own processes, tests and developers | not listed, though an internal command answers its own `--help`, headed "internal" | the same documents, after "Internal" | any time, with its readers and setters in the same change |
| Test | tests, harnesses and tools | none | the test set's document (section 8) | any time |

- **The host's variables** that a binary reads, like `HOME`, `PATH`
  and `XDG_*`, aren't ours to name. The common document (section 8)
  lists each and what it does: they're public in effect.
- **Variables a binary sets for the programs it runs:**
  - those with the tree's prefix are declared in that binary's table,
    in their set;
  - others' names, like `GIT_*` or `LC_ALL`, stay with the protocol
    that sets them.

## 5. Names

- **Environment variables:** `<TREE>_<NAME>` is public,
  `<TREE>_INTERNAL_<NAME>` internal and `<TREE>_TEST_<NAME>` test.
  `<TREE>` is the tree's name in capitals: `SKEIN`, `SMITH`, `JIG`,
  `TEMPER`, `HEARTH`. A variable's name says its set wherever a person
  meets it: in a shell, a unit or a script.
- **Commands and flags** keep their names when their set changes, since
  the table holds the set.
  - Words are lower case, with hyphens.
  - Flags are long, `--name VALUE` or `--name`, and `-h` is the only
    short one.
- **A flag has an environment twin only where the table declares one,**
  named by the flag's set: `--data` and `TEMPER_DATA`.
  - Twins are for what holds across a host or a session, like a
    deployment's directories. An invocation's choice stays a flag.
  - A flag wins over its twin.
- **Empty is unset,** for every variable, switches included.
- **Exit codes:** 0, done; 1, failed; 2, refused its arguments, after
  saying what was wrong and how to get help.
- **A delegated grammar stays its program's:** a binary acting as
  another program, as a fake git or a launcher, takes that program's
  arguments and exit codes. These conventions are for a binary's own
  grammar.

## 6. One table per binary

- **The binary's crate holds one table:**
  - its commands, with their positional arguments and flags;
  - the environment variables it reads, or sets under its tree's
    prefix.

  Each entry has its name, its set, its form, one line, what holds when
  it's absent, and notes.
- **The table's types and their rendering are skein's,** in
  `skein-shell` beside its settings (`../design/runtime/shell-startup.md`, 1.5, and `../design/runtime/shell-table.md`, 1),
  so every tree's binaries share one format. A tree's rows are its own.
- **Code reads the process's arguments and environment once,** in the
  binary's crate, through the table.
  - `std::env`'s `args`, `args_os`, `var`, `var_os`, `vars`, `vars_os`,
    `set_var` and `remove_var` are disallowed everywhere else, and so
    are `skein_shell::arguments` and `skein_shell::environment`, which
    read them for a binary's crate.
  - A lookup in the captured environment names a declared entry, not a
    string.
  - A helper another tree gives the binary takes the captured arguments
    and environment rather than reading the process's.
- **Two other places read the environment directly,** each read under a
  scoped `expect`, naming declared variables:
  - a build script, reading Cargo's variables and its own build-time
    ones;
  - a test harness, reading the test set through its tree's test table
    (section 8). A value that every test of a process must see alike,
    as skein's fuzzy sweeps' mode (`../design/testing/sweeps.md`, 4.3),
    is read once in the process.

  A name a build script hands the code at compile time (`env!`) is
  declared like any other, as internal.

## 7. Help

- **`<binary> -h`, `--help` and `help` print the same page,** in this
  order:
  1. one line: what the binary is;
  2. usage: its public forms;
  3. commands: each public command's form and one line;
  4. flags: the public flags, then `-h, --help` and `--version`;
  5. environment: the public variables it reads, each with its twin;
  6. one line on where to read more.
- **`<binary> COMMAND -h` or `--help`** prints that command: its forms,
  arguments, flags with their defaults, its variables and notes.
- **Pages,** for a binary that has them:
  - `<binary> help NAME` prints a page;
  - `help pages` prints their index;
  - `help --search WORDS...` searches;
  - `help commands` prints the binary's own table, not another's.
- **`--version`** prints the binary's name, version and commit, on
  every binary. It has no `version` command beside it.
- **The page:** lines fit 80 columns. Help goes to stdout, exits 0, and
  reads no directory and no configuration.

For example, once temper's tables are built, `temper-box --help` prints:

```
temper-box: temper on this machine, as one box.

usage:
  temper-box [--config DIR] [--data DIR] [--cache DIR] [--echo none|steps]
  temper-box COMMAND [ARGUMENT...]

commands:
  init [DIRECTORIES]                 Write a deployment that starts with
                                     temper's defaults.
  serve [DIRECTORIES]                Run a deployment in one process, until
                                     stopped.
  program-login [DIRECTORIES] NAME   Sign a program source in on this host.
  help [NAME | pages | --search WORDS...]
                                     Print this, a page, the pages, or a search.

flags:
  --config DIR, --data DIR, --cache DIR
                                     The deployment's three directories.
  -h, --help                         Print this.
  --version                          Print the name, version and commit.

environment:
  TEMPER_CONFIG, TEMPER_DATA, TEMPER_CACHE
                                     As --config, --data and --cache.

temper-box COMMAND --help prints one command; temper-box help pages lists the
pages.
```

## 8. The reference documents

- **Beside the table they come from,** in the directory of the crate
  that holds it, under `reference/`, so that a package reads only its
  own files (`temper/docs/design/draft/archive/own-files.md`, 2 and 3.5, the
  user's choice of 2026-11-29). The file names say the binary, since a
  crate's name needn't be its binary's:
  - for each binary, `<crate>/reference/<binary>-args.md` (its
    commands, arguments and flags) and `<crate>/reference/<binary>-env.md`
    (every variable it reads or sets, those other binaries of its tree
    read too and the host's among them);
  - `<crate>/reference/test-env.md`, for the test set, from the tree's
    test table: one table in its test-support crate, through which tests
    read them, the document in that crate.
    - temper's is `temper-test-env`'s
      (`temper/docs/design/cli/README.md`, 11.1);
    - skein's is the world harness's, `skein_world::test_env::TESTS`,
      a `TestTable` whose tree is `skein`, its document in
      `skein-world`. It holds the fuzzy sweeps' two variables
      (`../design/testing/sweeps.md`, 4.3), and skein's round brings the
      rest of skein's test set into it;
    - the other trees' come with their rounds.
  - A tree whose binaries have no table yet keeps its hand-written
    environment document the same way, in the crate that reads or sets
    what it lists: smith's, `smith-env.md`, naming `SMITH_CHECK_RESULTS`,
    is in `smith-protocol-machine`, which sets it, until smith's round.
- **No common page.** A variable that several of a tree's binaries read
  is in each one's environment document, rendered from that binary's
  table alone, so that each document depends on its own table and is
  checked in its own crate. A shared page would need every table of the
  tree, and with it each binary's document, which leaves out what the
  page holds, so the binaries' documents would be checked outside their
  crates. It is the smaller of the two ways
  `temper/docs/design/draft/archive/own-files.md`, 10 offers, which the user
  asked for, 2026-11-29.
- **Each is generated from its table:** public entries first, then
  "Internal", each with its set, form, default, line and notes. A test
  in the table's crate checks each byte for byte, reading it from the
  crate's own directory, and the tree's rewrite switch rewrites it
  there, as it does the tree's other generated pages. A change to an
  entry changes its document in the same commit. No test reads a
  reference under a `docs/` directory.
- **They're the contract** for what they list. Design documents cite
  them, by their path in the crate, rather than restate the names.

## 9. The checks

Each runs in the focused suite, in `tests/boundary/` unless it says
otherwise.

1. **Layout:** from `cargo metadata`, every binary target is
   `<tree>/bin/<name>/main.rs`, in a package named `<name>` with no
   library and no other binary.
2. **`main.rs`:** every binary target's source is at most 30 lines, the
   same files `tests/boundary/tests/repository/fail_stop.rs` reads.
3. **No features:** every workspace manifest, read as in
   `tests/boundary/tests/repository/direction.rs`: no member's manifest
   has a `[features]` table, or a `required-features`,
   `default-features` or `features` key anywhere in it, and no member's
   dependency is `optional`; no workspace crate's entry in the root's
   `[workspace.dependencies]` has `optional`, `default-features` or
   `features`. An external crate's entry there may choose its features,
   and no exception names a member. A member's dependency
   names a path or inherits, `workspace = true`: one with neither, a
   bare version among them, is a finding. Section 3's other rules for
   external crates are checked with the crate graph's checks
   (`tools/crates/design.md`, 3.3).
4. **Environment access:** clippy's `disallowed-methods` in every
   variant of `tools/lints/` lists section 6's functions
   (`../../../tools/lints/design.md`, 4). Each read says why with a
   scoped `expect` whose reason starts with what it is: the binary's
   capture, a build script, a test harness, or the round or milestone
   that removes it. smith's own clippy configurations, outside
   `tools/lints/`, take the rule in smith's round.
5. **Declared names:** every token `<TREE>_[A-Z0-9_]+` in the tracked
   files outside a `docs/` directory (code, scripts, manifests and CI),
   but the reference documents of section 8, is declared in a table or
   in the test set's document, in the set its name says. Every declared
   variable is read or set somewhere. The declarations it reads are the
   environment documents of section 8, each tracked
   `<tree>/<directory>/<crate>/reference/<name>-env.md` outside `docs/`;
   a reference document, `-args.md` or `-env.md` there, is no read or
   set of what it names, as a design document is none.
   Made-up names in tests' data take no tree's prefix, so the check
   needs no exclusion for them. The tokens `SKEIN_SET`,
   `SMITH_SET`, `JIG_STORE_SET` and `JIG_SET` name owner sets, Rust
   constants (`jig/docs/design/protocol/store/opening-owners.md`, 1), not
   variables, and are not findings. This exemption is those four names,
   not a suffix rule.
   The check reads each file once and splits it into its words (maximal
   runs of ASCII letters, digits and `_`) in one pass, looking each word
   up among the trees' prefixes and the declared names: its cost grows
   with the tree's bytes, not with the bytes times the names declared.
6. **Documents:** each binary's generated documents match its table, in
   the tests of the crate that holds it, read from that crate's
   `reference/` (section 8).
7. **Help,** in each binary's step tests:
   - `-h`, `--help` and `help` print the same page, listing exactly the
     public entries;
   - an internal command's `--help` says it's internal;
   - `--version` prints the name, version and commit.

Checks 1, 2, 3 and 5 carry exceptions in their source, each with the
round or milestone that removes it:

- the other trees' binaries and names, until their own rounds;
- temper's own, until the milestone of
  `temper/docs/design/draft/cli.execution.md` that brings each into line
  lands and removes its exception;
- the fuzz targets, permanently (the user, 2026-12-05). A fuzz target
  is no package of its own, and its `main` is libFuzzer's, so it fails
  check 1 and the fail-stop check
  (`tests/boundary/tests/repository/fail_stop.rs`;
  `programming-model.md`, 2). Both name it as `<package> <binary>`, its
  `until` being `never: a fuzz target`. Both list the issuer world's
  four, `skein-oauth-issuer-world authorize`, `bearer`, `state` and
  `token`, and the HTTP world's three, `skein-http-world client`,
  `events` and `server`, the HTTP three before their targets are built
  (the user, 2026-12-05). A change that adds a later target adds its
  two exceptions, and the change that removes one removes them. Check 2
  needs none: the target's source is one line.

A check's exceptions only shrink, but for a fuzz target's, added with
its target: one that no longer matches anything fails its check, so the
change that brings a thing into line removes its exception. Until the
HTTP world's three targets are built, an exception whose `until` is
`never: a fuzz target` doesn't fail for matching nothing (the user,
2026-12-05); the change that builds them removes that leniency, from
this section and from the checks, with them.

## 10. Later

- smith's, skein's, jig's and hearth's binaries and names, each in its
  tree's own round of these conventions. Skein's round moves the rest of
  its test names into its test table, beside the fuzzy sweeps' two.
- Shell completions, and `NO_COLOR`.
