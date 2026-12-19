Contract: the code's rules for a tree's test layout: where step tests, worlds and shared test kits live, what may depend on a world, and the two test-only crates that may hold `unsafe`; the root `AGENTS.md`, skein's foundation (`programming-model.md`, `testing-strategy.md`) and `tests/boundary`'s repository rules depend on it.

# Testing skein: layout

## 1. Layout

```
crates/*/src/tests.rs                 step tests, or a module per area under src/tests/
crates/*                              step crates, fakes that ship among them (a fake a world or a playground ships)
testing/*                             what the tests of more than one crate share: kits, harnesses, fixtures crates
tests/<name>                          a crate of outside tests, named by its path: a machine's, a part's or a fake's worlds
tests/<name>/transcripts              a machine world's transcripts, beside its tests
tests/**/tests/suite/*.rs             a crate's focused tests
tests/**/tests/suite/fuzzy/*.rs       its fuzzy tests: sweeps over many seeds
tests/**/tests/<layer>/main.rs        a mixed binary's tests that replay at their highest layer
tests/clippy.toml                     what the crates under tests/ may not use
examples/<name>/*                     an example: its layers, a crate each
```

**A world's library is its own.** No package, whichever tree it's in, depends on a package under `skein/tests/`: what a second crate needs from a world lives in a kit under `testing/` (../../foundation/testing-strategy.md, 7), and the world's own suite reads it through its library, which re-exports the kit. No `#[path]` under `skein/` reaches outside its package. `tests/boundary/tests/repository/skein_worlds.rs` holds both, for `skein/` alone: it doesn't read the worlds under smith's and temper's `tests/`, and packages still depend on those. It reads the sources in one walk: git lists the tracked Rust sources once and each is read once, and a source both of its rules parse is parsed once. A source git doesn't track is in neither rule.

**A package reads its own files:** what another package's tests or code read of a file comes through its owner's Rust API, a `pub const` embedding the owner's own file or a function reading it, and the reader depends on the owner. A corpus a kit serves is in that kit; a crate's fixtures that other crates read are in its fixtures crate (../../foundation/cli.md, 3). A fixtures crate that holds bytes alone depends on nothing, so the crate's own step tests read it too and keep no copy; a fixture a crate's step tests share with a world, which no crate may name, is held in each, as `skein-llm`'s response heads are.

`crates/*` keeps step tests in `src/`, not `tests/`; outside tests are
crates under `tests/`, named by path. Some crates still load a sibling
`*_tests.rs` through `#[path]` or hold an inline test module; moving
them is listed as unbuilt work. Fakes follow this too: the forge
domain's memory test, the peers' tests and the checkout's are there;
protocol fixtures are in `src/tests/`. A test crate is ordinary Rust
(../../foundation/programming-model.md, 10.2). Its binaries share its
`src/` library: the simulator's harness and scripted exchange, a suite
backend, lib's naive comparisons, a machine's world and, through its
re-exported kit, the reference parser it is checked against,
and its tests share the `suite` binary: focused modules under
`tests/suite/`, seeded sweeps under `tests/suite/fuzzy/`. Mixed binaries split within their package:
`tests/<layer>/main.rs` holds tests that replay at their highest layer;
`suite` keeps real tests. Module paths and `fuzzy::` stay.
`tests/clippy.toml` bans what would
make a run unrepeatable: hash maps with a random seed, the system clocks,
threads. Each backend of the conformance suite is implemented beside the
tests that run the suite against it. The global allocator a binary
declares covers the whole binary; memory modules are `tests/suite/memory.rs`, and `tests/suite/fuzzy/memory.rs` for a sweep
under scenario ceilings (../../foundation/testing-strategy.md, 8). Each binary that checks
memory declares the counting allocator once.

What a crate under `testing/` holds is shared by the tests of more than
one crate, and is ordinary Rust on a lint profile, each with a
`clippy.toml` of its own, or the step crates'.
`skein-heap` needs `unsafe` for its global allocator, an `unsafe impl`.
../../foundation/programming-model.md (1, 2.1, 10.2) confines `unsafe` to the ring adapter
in code a service runs, and in tests to this allocator and the fork kit's
process boundary below. Both are test-only crates, never linked into a
service. The allocator allows its `unsafe` in
place, with a scoped
`#[expect(unsafe_code, reason = "…")]` and a `SAFETY` comment on each
block.

**A sweep's fork** is `skein-fork`, on the `ring` lint profile. One
documented module holds its scoped `unsafe` for `fork`, `waitpid` and
`_exit`, and for `fcntl` and `kill`, with which the reach conformance
scenario observes what a child inherits. A single-threaded test world
calls `split` at a cut, after stdout and stderr are flushed. The child
continues with its owned state; its first panic prints through the panic
hook and exits 101 without unwinding into libtest. `passed` exits a child
with code 0 and returns in the parent. The parent reaps its child and
receives `Exit::Code` or `Exit::Signal`; a child cannot fork again. Each
parent waits for each child, so the suite's CPU includes its descendants
(../../foundation/testing-strategy.md, 8.1). The kit supplies the process boundary alone;
the consuming harness takes the crash and checks every cut.

**A table test's rows** are `skein-rows`, on the `harness` lint profile.
`skein_rows::check(rows, body)` takes rows of `(&'static str, R)` and a
`body: Fn(R)`, and runs the body on each row in order, naming the row
before it runs: a line `skein-rows: row <name>` on stderr, through the
test harness's capture, which the runner prints for a failed test.
Nothing catches a panic (../../foundation/programming-model.md, 10.4),
so the first failing row, an `assert_eq!`'s panic as any other, ends the
table and its test, its name the last line before its message, and the
rows after it don't run. Rows carry data (../../foundation/testing-strategy.md, 10): the kit
hands a body the row's data and never its name. Fewer than two rows, or
two rows of one name, panics before any row runs: the caller's bug, an
assertion no test triggers. A test
that reads what an earlier row of its process would disturb, such as a
heap ceiling, stays a test of its own. The kit shares nothing between
rows; a fixture a body builds is built per row. The kit has no helper
that expects a panic, as no kit has: a row that would panic tests an
assertion, which goes, or a refusal, which its body reads as a value.

**A test's paths** are `skein-scratch`'s `paths`, read when the test
runs (../../foundation/testing-strategy.md, 8): its package, its tree,
its workspace, the target's scratch space and the binaries it starts.
A binary of the test's own package is `paths::binary(name)`, from
`CARGO_BIN_EXE_<name>`, which cargo and nextest set for that package's
binaries alone. A binary of another package, which the tier builds
first with `cargo build -p <package> --bin <name>`, is
`paths::built(package: &str, name: &str) -> PathBuf`: the file `name`
in the nearest directory above the test's executable that holds a file
of that name. Cargo puts that binary in the target's profile directory
and the test's executable somewhere below it, in `deps/` or, with the
pinned nightly's cargo, in `build/<test package>/<hash>/out/`, so no
count of directories finds it; a directory of that name, such as
`build/<name>/` for a package named as its binary, is passed over.
Where no directory above holds the file, `built` fails naming the
test's executable and the command that builds it. Every world that
starts another package's binary takes it from `built`: jig's and
temper's browser worlds, skein's browser suite and the UI example's
tier. None counts directories up from its executable. A kit under a
tree's `testing/`, which any package's test may call, takes every
binary from `built`, its own callers' package's too, and never from
`paths::binary`.

A fake that runs as a step machine, as `skein-echo-client` does,
is held to the subset instead (../../foundation/testing-strategy.md, 4): it has no
`clippy.toml` of its own, so the step crates' applies.

A machine's worlds are a crate of their own, `tests/<machine>`, with its
transcripts in `transcripts/` beside its tests. The minimal machine joins
the io worlds with files and processes; the protocol worlds are a crate
of their own, `tests/protocol`.
