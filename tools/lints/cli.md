Contract: `lints.py`'s and `panics.py`'s command lines and output, and the forms of the lint blocks, `clippy.toml` files and `panics.txt` they govern; the gate (`.config/gate/README.md`), the repository step's lints test (`tests/boundary/tests/repository/lints.rs`), `CODING.md`'s rule for a new crate and every package and `clippy.toml` in the trees depend on it.

# The lint tools' command lines

What the tools are for and why is their map, [`README.md`](README.md). Both run from the
repository root, on the working tree, with Python's standard library alone.

## `lints.py`

```sh
python3 -I -B tools/lints/lints.py [--set NAME | --write] [PATH...]
```

- **No option:** checks. With no PATH it reads the four trees, `skein`, `jig`, `temper` and
  `hearth`. A PATH narrows the read to the files below it, by whole path components (`jig/bb`
  selects nothing of `jig/b`); a file outside the four trees is never read, whatever PATH says.
- **What it reads:** each manifest `PATH/Cargo.toml` of the root `Cargo.toml`'s
  `workspace.members`, each read once, and each file named `clippy.toml` that git tracks.
- **`--set NAME PATH...`:** NAME is a profile, `step`, `harness`, `binary` or `ring`, and PATH is
  required. Each selected manifest's block is replaced by NAME's definition, and the comment lines
  directly above the block are deleted; a manifest with no block gets the definition appended.
  Then it checks.
- **`--write [PATH...]`:** rewrites each selected manifest's block from the definition its header
  names, then each selected `clippy.toml` whole, as the variant its header names plus a newline.
  Then it checks.
- `--set` and `--write` exclude each other.

Exit codes:

- `0`: no finding.
- `1`: at least one finding.
- `2`: a usage error, the usage text and the error on stderr: an unknown option or profile,
  both `--set` and `--write`, `--set` without PATH (`--set needs PATH...`), or, in a writing mode,
  `PATH: block names no profile` or `PATH: file names no variant`. Files written before the error
  stay written.

Output, on stdout, one line per finding, manifests in path order, then `clippy.toml` files:

- `PATH: no block`
- `PATH: a second block`: a further `[lints` table after another table, or one `[lints` header
  twice in the block.
- `PATH: matches no profile; line 1: 'FIRST' (unknown name)`: the header names no definition.
- `PATH: matches no profile; NAME line N: 'GOT', expected 'EXPECTED'`: the first line N where the
  block departs from NAME's definition; `'<end>'` stands for a line past either's end.
- The same two forms with `variant` for a `clippy.toml`.

and last, always, `N findings`. Lines are quoted as Python's `repr` quotes them.

## The forms `lints.py` governs

- **The definitions:** `tools/lints/profiles/NAME.toml` and `tools/lints/clippy/NAME.toml`; a
  file's name is its definition's.
- **A manifest's block** runs from its first line starting `[lints]` or `[lints.KEY]` to the line
  before the next table that isn't a `[lints` one, trailing blank and comment lines left out. It is
  its profile's definition, byte for byte but for white space at its end. Its first line names it:
  `[lints]` is `step`, whose whole block is `[lints]` and `workspace = true`; any other is
  `[lints.rust] # NAME`, exactly.
- **A `clippy.toml`** is its variant's definition, byte for byte but for white space at its end.
  Its first line names it: `# clippy variant: NAME.`, exactly.
- **Catching a panic:** every `clippy.toml` git tracks, in the four trees or not, holds these two
  lines in its `disallowed-methods`, exactly:

```toml
    { path = "std::panic::catch_unwind", reason = "nothing catches a panic, tests included (skein/docs/foundation/programming-model.md, 10.4)" },
    { path = "std::panic::resume_unwind", reason = "nothing catches a panic, tests included (skein/docs/foundation/programming-model.md, 10.4)" },
```

- **The process's arguments and environment:** every variant's `disallowed-methods` lists
  `std::env`'s `args`, `args_os`, `var`, `var_os`, `vars`, `vars_os`, `set_var` and `remove_var`,
  and `skein_shell::arguments` and `skein_shell::environment`, those two `allow-invalid`. A read is
  a scoped `#[expect(clippy::disallowed_methods, reason = "...")]` whose reason starts with what
  it is: the binary's capture, a build script, a test harness, or the round or milestone that
  removes it (`skein/docs/foundation/cli.md`).

## `panics.py`

```sh
python3 -I -B tools/lints/panics.py [--write]
```

It counts, in each file git tracks whose name ends `.rs`, the lines naming `catch_unwind` as a
whole word, the lines naming `resume_unwind` as a whole word, and each `#[should_panic` attribute
on a line whose first text after blanks isn't `//`. All three patterns are refused: any count of
one is a finding.

- **No option:** checks the counts against `tools/lints/panics.txt`.
- **`--write`:** with no finding, rewrites each list line to the count now and drops a line that
  reaches 0, keeping comment lines where they stand; with no list, writes the three header lines
  and a line for each count. It never raises or adds a line, and with any finding it writes
  nothing.

Exit codes: `0` with no finding, `1` with any; `2` for a usage error, the usage text on stderr.

Output, on stdout. Without `--write`, first a notice for each list line above its file's count,
which is no finding: `PATH: PATTERN count N, list L; lower with --write`. Then one line per
finding, the list's in line order, then the files', sorted:

- `tools/lints/panics.txt: no list; initialize with --write`
- `tools/lints/panics.txt: line N: expected PATH PATTERN COUNT (count at least 1)`
- `tools/lints/panics.txt: line N: PATTERN is refused; no line names it`
- `tools/lints/panics.txt: line N: repeated PATH PATTERN`
- `tools/lints/panics.txt: line N: PATH PATTERN is out of order`
- `PATH: PATTERN count N, refused`
- `PATH: PATTERN count N exceeds list L`

and last, always, `N findings (skein/docs/foundation/programming-model.md, 10.4)`.

## `panics.txt`

A line starting `#` is a comment. Any other line is `PATH PATTERN COUNT`, split at its last two
spaces: a relative path ending `.rs` with no empty, `.` or `..` component and no tab, CR or LF; one
of `catch_unwind`, `resume_unwind` and `should_panic`; and a decimal count of at least 1. Lines
sort by path, then by pattern in that order, one line at most for a path and a pattern; a path
with no line for a pattern is listed at 0. A line naming a refused pattern is a finding, so with
all three refused the list is its three header lines, which `--write` writes when there is none:

```
# The count of catches.
# --write lowers this list; nothing raises it.
# Refused, so no line names them: catch_unwind, resume_unwind, should_panic.
```
