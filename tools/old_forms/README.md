# Old forms

## Purpose

`old_forms.py` is the shared engine of the trees' old-forms ratchet: each count of a form the
trees are moving away from (an old helper, a banned word in comments, a missing citation) may
only fall. Each tree's `scripts/old_forms.py` names its forms and exemptions and hands them to
this engine, which counts them in the tree's tracked Rust and compares the counts with the
tree's baseline file. Its command line, its configuration and the baseline's form are
[`cli.md`](cli.md).

## Ideas

- **A tree's entry:** `scripts/old_forms.py` in each tree loads the engine by absolute path with
  `runpy`, supplies its configuration as module globals and calls the engine's `main`. The
  engine holds no tree's forms.
- **A form:** a named count, either a regular expression whose matches count or a computed form
  that receives the selected text, the file's path, the tree root and the repository root.
  Forms are ordered; that order is the baseline's.
- **Three views of a file,** from one scanner that tells nested block comments, line and doc
  comments, raw and escaped strings, characters and lifetimes apart:
  - **code**, which keeps string contents with ordinary literal escapes replaced by separators;
  - **syntax**, with every literal masked, for `SYNTAX_FORMS`, so that a string describing an
    attribute, a loop or a struct literal doesn't count as code;
  - **comments**, doc comments included, for `COMMENT_FORMS`, whose rows carry a `comment:`
    prefix.
- **Narrowing a form:** `MARKERS` (a file holding none of a form's markers isn't searched),
  `WORDS` (search only the file's identifiers), `EXCLUDE` path prefixes, `INCLUDE` path
  expressions, and `EXEMPT` exact names or names allowed under given qualifiers.
- **Shared computed forms** the trees take: a banned word and its `-ly` form across prose and
  snake, camel and upper case names; a keyword outside test code; `.windows(` calls inside test
  code; complete `Limits` struct literals with no struct update at their outer level (a
  `file_layer::Limits`, which a reader writes out on purpose, excepted); and Markdown paths in
  comments that name no tracked file.
- **Test code:** files under `tests/` or `benchmarks/`, `tests.rs` and `*_tests.rs`, and items
  marked `#[cfg(test)]` or `#[test]`.
- **The baseline:** each tree's `scripts/old-forms.txt`, a count per form in the forms' order,
  with comment lines, including `# Raised:` lines saying who raised a count and why.

## Invariants

- A count may only fall: a count above its baseline fails the check, naming each form, and a
  count below it is reported for lowering with `--write`.
- `--write` lowers counts and appends new forms at today's counts; it never raises a count: with
  a count above its baseline it fails and writes nothing. Comments survive a rewrite.
- The baseline's rows are a prefix of the configured order, each form once, no count negative.
- Only tracked Rust files below the current tree count, never a path with a `generated`
  component or one under the tree's `EXEMPT_DIRECTORIES`.
- The citation form checks a file's existence, never a section number; URLs don't count, and
  each missing occurrence counts.

## Edges

- Each tree's `scripts/old_forms.py` and `scripts/old-forms.txt` are its callers and its data;
  the smith, jig and temper trees keep their own entry suites beside them
  (`scripts/test_old_forms.py`).
- The pre-push check (`tools/pre-pr/pre_pr.py`) runs each touched tree's entry from its root.
- The merge job (`tools/merge/merge.py`) runs an entry with `--write` to recount a conflicted
  baseline.

## Decisions

- One engine, forms in the trees: the scanner and the ratchet are shared, and each tree's
  vocabulary stays its own.
- Mask literals for syntax forms, and keep them for code forms: a word form must see names in
  strings, a syntax form must not see a loop described in a message.
- Counts that only fall rather than a ban: old uses go as work touches them, and no new one is
  added unseen.
- Resolve a bare document name across every tree's tracked Markdown: short citations name
  documents anywhere.

## In the code

`old_forms.py`: `split_source` (the scanner and its three views), `count_text` and `counts`,
the computed forms (`banned_word`, `domain_keyword`, `test_windows`, `full_limits`,
`dead_citations`), `main` (the ratchet). `test_old_forms.py` runs the engine and each tree's
entry against scratch sources.

```sh
cd smith && python3 -I -B scripts/old_forms.py
python3 -I -B tools/old_forms/test_old_forms.py
```

## Contracts

- [`cli.md`](cli.md): the entries' command line, the configuration a tree supplies and the
  baseline's form.

## Open questions

None.
