# Lint profiles and the count of catches

## Purpose

How every package of skein, jig, temper and hearth gets its lints and its `clippy.toml`, what
holds them there, and the count that holds what no lint can: catching a panic. The rules
themselves are skein's foundation (`skein/docs/foundation/programming-model.md`,
`testing-strategy.md` and `cli.md`); this tool says how they reach a crate. It serves whoever
adds a crate or changes a lint policy, and the gate that refuses drift. Its command lines and the
forms of the files it governs are [`cli.md`](cli.md).

## Ideas

- **A profile:** one lint block, the text a manifest holds, written once in `profiles/`. Cargo
  shares among members only the root's `[workspace.lints]`, all or nothing, with no named tables,
  so a package either takes that table or keeps a block of its own that `lints.py` holds equal to a
  profile. Four profiles:
  - `step`: the root's `[workspace.lints]`, the step subset; for every crate held to it, and any
    crate under `testing/` or `tests/` held to the step crates' lints.
  - `harness`: ordinary Rust for test code, the worlds, kits, fakes and development tools, with
    `wildcard_enum_match_arm` allowed.
  - `binary`: `harness` with that lint denied, for ordinary Rust that ships and holds no ring.
  - `ring`: for a shell on the ring and the crates that keep documented `unsafe`: no silent casts,
    overflow or panicking indexing, and `unsafe` small and documented.
- **A variant:** one `clippy.toml`, written once in `clippy/`: `step` (the subset's bans, at a
  tree's root), `ordinary` (one thread, one loop, a seed replays; in a tree's `tests/` and in each
  ordinary crate elsewhere) and `ring` (ordinary's bans, no std handle that closes on drop, no
  shared ownership; in the crates on the ring and those that play the kernel). Clippy reads only
  the nearest `clippy.toml` above a manifest, so one copy covers a directory's crates.
- **A copy:** a package's block or a `clippy.toml`, byte for byte a definition, whose first line
  names it. A crate's profile and its variant are separate choices: `skein-sim` is on `step` with
  `ring`'s bans.
- **An exception:** a scoped `#[expect(lint, reason = "...")]` on the item, or at the crate's
  root when the whole crate has one reason; never a manifest of its own.
- **The count of catches:** per tracked `.rs` file, the lines naming `catch_unwind` or
  `resume_unwind` and the `#[should_panic]` attributes outside comment lines, held against a list,
  `panics.txt`, that only falls. A pattern that reaches none is refused for good, through the
  constant `REFUSED`; all three are refused now, so the list holds its comment lines alone.

## Invariants

- Each workspace member under the four trees has exactly one lint block, equal to a profile; each
  tracked `clippy.toml` under them equals a variant. `lints.py` reports 0 findings on main.
- A change of policy is one edit: the definition, then `lints.py --write` to follow it.
- No profile allows a `disallowed_*` lint (`test_lints.py` holds it).
- Every `clippy.toml` git tracks, wherever it is and whoever writes it, ends its
  `disallowed-methods` with the same two entries banning `catch_unwind` and `resume_unwind`; no
  `#[expect]` ever covers them.
- Every variant bans reading the process's arguments and environment; a read is a scoped
  expectation whose reason starts with what it is.
- A copy whose nearest parent holds the same variant is deleted.
- The count only falls: a count above its line, or any count of a refused pattern, is a finding;
  `--write` lowers lines and never raises or adds one, and writes nothing while a finding stands.
  A file that moves takes its lines with it in the same change; `REFUSED` never shrinks.

## Edges

- Reads the root `Cargo.toml`'s `workspace.members` (and, through `step`, its
  `[workspace.lints]`), the paths git tracks, and the working tree. Python's standard library
  alone, run from the repository root.
- The repository step's lints test (`tests/boundary/tests/repository/lints.rs`) runs `lints.py`,
  `panics.py` and `test_panics.py`, and checks the two ban lines in every tracked `clippy.toml`;
  the gate (`.config/gate/README.md`) runs both tools and both test files.
- `CODING.md` has a new crate take its profile with `lints.py --set`.
- smith's packages and `clippy.toml` files and the root `tests/` sit outside the four trees: the
  tool doesn't read them, and only the boundary test holds their ban lines.

## Decisions

- Copies checked by a tool, not shared tables: Cargo has no named lint tables.
- Four profiles where the request named three: `binary` held two regimes, and one block for both
  would loosen the ring's shell or raise every crate on `binary` to the ring's lints.
- `harness` allows `wildcard_enum_match_arm`: listing every variant to pick one event costs
  hundreds of lines and checks nothing; a test keeps an exhaustive match where breaking the build
  is the point. `binary` denies it: a new variant must not build silently in code a user runs.
- `ring` denies `unsafe_code` rather than forbidding it, so the ring adapter can expect it in
  place; a crate there with no `unsafe` says `#![forbid(unsafe_code)]` at its root.
- Each kit under `testing/` keeps its own copy instead of one `testing/clippy.toml`: step crates
  sit beside the kits, and clippy would hand them the looser bans.
- Both a ban and a count: clippy sees a call under any name, a re-export included; the count reads
  every tracked Rust file, fixtures clippy never compiles among them, and alone refuses
  `#[should_panic]`, which no lint can ban.
- A header names its definition and cites nothing, so a copy never points at a document.

## In the code

- `lints.py`: `block` (a manifest's lint block), `name` (the header), `difference`, `check`,
  `main`; definitions in `profiles/*.toml` and `clippy/*.toml`.
- `panics.py`: `counts`, `read_list`, `PATTERNS`, `REFUSED`, `main`; the list `panics.txt`.
- `test_lints.py` and `test_panics.py` build a small repository per test.

## Contracts

- [`cli.md`](cli.md): both command lines, their output and exit codes, and the forms of the lint
  blocks, the `clippy.toml` variants and `panics.txt`.

## Open questions

- Four profiles or three, awaiting the user: the request names `step`, `harness` and `binary`.
- Where the check runs, awaiting the user: the request has it run in a step outside this
  repository, beside the citation check.
