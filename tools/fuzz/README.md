# Coverage-guided fuzz runs

## Purpose

`tools/fuzz/run` builds the fuzz targets the worlds hold and fuzzes each from its seeds for its
time. It replays each failure alone, minimises each one that fails again, measures what the
seeds and the final corpus reach, and lists each function no input entered. Its report gives
each finding's signature, its smallest input and how to replay it, so that the target's owner
can fix it. It is run by hand, off the gate: no target runs in the gate, the delivery check or
a campaign. The targets and the properties they check are the worlds'
(`skein/docs/foundation/testing-strategy.md`). Its command line, table and report are
[`cli.md`](cli.md).

## Ideas

- **The table,** `targets.toml`: each target's package, seeds, dictionary, longest input, lead
  and covered sources, in the order a run takes them. It is checked whole before anything runs.
- **Seeds:** reviewed local test fixtures alone, with no real endpoint and no credential, read
  from the commit and led by the target's `lead` zero bytes (the HTTP worlds draw from their
  first eight bytes). Seeds of the same bytes are one input. The ordinary suites keep their
  fixtures unchanged.
- **Two builds per package:** cargo-fuzz's own (release, AddressSanitizer) and a coverage build
  in a target directory of its own, so that neither undoes the other.
- **A run of a target:** seed its corpus, replay the seeds once, measure their coverage, fuzz
  for the target's seconds, replay each failure alone, minimise each finding, measure the final
  corpus, list the gaps. `--seeds-only` replays and measures the seeds alone and makes no input.
- **A failure** ends a fuzzing process with an input libFuzzer wrote; fuzzing starts again from
  the corpus for the seconds left, so a target's time is spent whatever it finds. A failure
  before libFuzzer's `INITED` line came from the starting corpus and ends the target's fuzzing.
- **A failure's kind and first line,** read from its output in a fixed order: timeout,
  out-of-memory, leak, memory (AddressSanitizer, cut before its addresses), panic (the panic's
  message), else crash. A panic aborts with libFuzzer's deadly signal too; the order reads it
  as a panic.
- **A finding:** the failures that fail again alone and share a **signature**, the target, the
  kind and the replay's first line with each run of ASCII digits read as one `N`, the rule the
  tiers' campaigns use. It keeps its count, its smallest input and a replay command.
- **A failure that doesn't replay** passed alone: reported, no finding. What only a fuzzing
  process's state brings about, such as memory grown across inputs, fails this way.
- **A seed failure:** the seeds' replay failing means the target or the code beneath it has
  drifted; it is reported apart, naming the seeds, and the target isn't fuzzed.
- **Coverage and gaps:** `llvm-cov export`'s file summaries for the files under the target's
  `sources`, summed; a function under them none of whose instantiations ran is a gap, named by
  its file and its demangled name.

## Invariants

- Nothing in the checkout: what the run writes is under `--out` and the corpora's root, both
  outside the checkout; its builds are in Cargo's target directory. Of cargo-fuzz's commands it
  calls `cargo fuzz build` alone and runs the built binaries itself, with their artifacts and
  profiles under `--out` and the core-file limit at nought.
- A finding replays at its commit: the run is refused on a checkout whose tracked files differ
  from `HEAD`, and seeds and the dictionary are committed regular files read from the commit.
- Everything is refused before anything runs where the tools or the checkout aren't what the
  run pins: the host, cargo-fuzz's release, `llvm-tools`, the table.
- Every process has a bound; fuzzing's is its seconds plus a grace. A process stopped at its
  bound is the target's error, but for a minimising, which then keeps the input it had.
- The report is rewritten whole as each target ends, so a run cut short keeps the targets it
  finished. Nothing under `--out` or the corpora's root is cleared.
- Invalid or missing coverage is the target's error, never nought.
- Every `[[bin]]` of every package marked `cargo-fuzz = true` has its entry in the table; the
  tests hold the committed table to this and to the run's checks.

## Edges

- Reads the targets the worlds hold: `skein/tests/http` and `skein/tests/oauth-issuer`, their
  seeds and dictionaries; the toolchain `rust-toolchain.toml` pins, with its `llvm-tools`.
- The fuzzing designs of the HTTP machines and the OAuth issuer (`skein/docs/design/net/http/`,
  `skein/docs/design/oauth/`) and skein's testing strategy say what the targets check and point
  here for running them.
- `.config/fixture-readers.toml` names `fixtures/` as `test_run.py`'s.
- A finding goes to its owner: a fix is pinned in the lowest tier that shows it, the input's
  bytes in a transcript or a test, never a committed crash file. The run files and commits
  nothing.

## Decisions

- Run the built binaries rather than `cargo fuzz run`, `tmin` and `coverage`, which write into
  the package; a finding's replay command, for its owner, is `cargo fuzz run` itself.
- The coverage build uses legacy symbol mangling and the run demangles a gap's name itself,
  dropping its hash and generic arguments, because the pinned `llvm-tools` hold no demangler;
  rustc warns, the coverage is the same, and a gap is found by its file and first region.
- One pinned cargo-fuzz release, refused otherwise; another is taken by changing the pin.
- The fuzzing limits (`-timeout`, memory limits, `max_len` 65536) and the default 600 seconds
  are proposals the user took until runs measure them.
- The default `--out` is a fresh directory in the system's temporary directory, not beneath
  Cargo's target directory.
- Minimising runs the built binary with libFuzzer's own crash minimiser, as `tmin` does, and
  keeps its input only where it fails with the finding's signature.

## In the code

`run` (Python, executable): `arguments` and `prepare` (the command and its refusals),
`load_targets` (the table's checks), `build`, `fuzz_target` and `steps` (a target's run),
`failure` and `signature` (findings), `coverage` and `demangle`, `report` and `summary` (its
files). `test_run.py` runs it offline with fakes for cargo, rustc, the targets and the LLVM
tools, printing `fixtures/`.

```sh
tools/fuzz/run --seeds-only
python3 -I -B tools/fuzz/test_run.py
```

## Contracts

- [`cli.md`](cli.md): the command line, its refusals and exit, `targets.toml`'s form, and
  `fuzz.json`'s.

## Open questions

None.
