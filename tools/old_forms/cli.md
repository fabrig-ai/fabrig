Contract: the old-forms entries' command line and output, the configuration a tree's `scripts/old_forms.py` supplies to `old_forms.py`, and the baseline's form; each tree's entry and baseline, the pre-push check (`tools/pre-pr/pre_pr.py`) and the merge job's baseline recount (`tools/merge/merge.py`) depend on it.

# The old-forms ratchet's command line

What the ratchet is for and how it reads Rust is its map, [`README.md`](README.md).

## Arguments

```sh
cd TREE
python3 -I -B scripts/old_forms.py [--write]
```

From a tree's root, inside a git repository. A tree's entry passes its own module globals to
the engine's `main`. Without `--write` it checks; with `--write` it initialises or lowers the
baseline.

## Exit codes

- `0`: no count is above its baseline; with `--write`, the baseline written.
- `1`: a count is above its baseline. On standard error, one line per such form,
  `FORM: count N, baseline M`, then the tree's `RULE`. Nothing is written, `--write` or not.
- `2`: a usage error (argparse's usage and message on standard error), among them:
  - `BASELINE is missing; initialize with --write`, without `--write`;
  - `invalid BASELINE: expected each form once, in order, with nonnegative counts` (or the
    parse's own error);
  - `BASELINE records no FORM, ...; initialize with --write`, where forms were added since,
    without `--write`.

A git failure or an unreadable source ends it with Python's traceback, exit 1.

Without `--write`, each count below its baseline is reported on standard error,
``FORM: count N, baseline M; lower with `python3 -I -B scripts/old_forms.py --write` ``, and the
exit is 0.

## The baseline

The file `BASELINE` names, each tree's `scripts/old-forms.txt`. Each line is a comment (it
starts `#`), blank, or a row `FORM COUNT`, COUNT a non-negative integer. Rows are each form
once, as a prefix of the configured order: `FORMS` in order, then `comment:NAME` for each of
`COMMENT_FORMS`. A count rises only by hand, with a `# Raised:` line saying who and why.

`--write` rewrites each row with today's count and appends a row for each form not yet
recorded, keeping every other line as it was. A missing baseline is created from `HEADER`
followed by a row for every form.

## A tree's configuration

The globals of the tree's `scripts/old_forms.py`:

- **`FORMS`** (required): an ordered dict of form name to a compiled regular expression, whose
  matches count, or a callable `(text, path, tree, repository)` returning a count. `path` is
  the file's path from the tree root; `tree` and `repository` are their roots.
- **`COMMENT_FORMS`:** the same, applied to comments and doc comments alone; their baseline rows
  and their keys in every option below are `comment:NAME`.
- **`SYNTAX_FORMS`:** names in `FORMS` applied to code with every literal masked; the others see
  code with comments removed and string contents kept, ordinary escapes replaced by separators.
- **`MARKERS`:** form key to strings; a file's text holding none of them isn't searched for it.
- **`WORDS`:** form keys searched over the text's identifiers alone (qualified names kept whole,
  narrowed to those holding a marker where the form has markers).
- **`EXCLUDE`:** form key to a path prefix or a tuple of them, skipped for that form.
- **`INCLUDE`:** form key to a compiled expression a path must match for that form.
- **`EXEMPT`:** form key to a collection of exact matches not counted, or to a dict of match to
  the qualifiers (`a::b` before `::`) under which it isn't counted.
- **`EXEMPT_DIRECTORIES`:** path prefixes skipped for every form.
- **`BASELINE`** (required): the baseline's path, from the tree root.
- **`HEADER`** (required): the comment lines a new baseline starts with.
- **`RULE`** (required): the line printed after a raised count.
- **`description`:** the `--help` text; the engine's docstring by default.

The engine reads the tracked files matching `*.rs` below the working directory, but any path
with a `generated` component.

## Shared computed forms

A tree takes these from the engine's globals, as `ENGINE['name']`:

- `banned_word(WORD)`: counts WORD and `WORDly` among the words of prose and snake, camel and
  upper case names.
- `domain_keyword(KEYWORD)`: counts KEYWORD as a whole word outside test code.
- `test_windows`: counts `.windows(` calls inside test code.
- `full_limits`: counts struct literals of a type whose last name is `Limits`, with no struct
  update at their outer level, but `file_layer::Limits`.
- `dead_citations`: counts each Markdown path in the text that names no file, resolved from the
  repository, the tree, the source's directory or the tree's `docs/design/`, and a bare name
  against every tracked Markdown file; URLs are skipped.

Test code is a file under `tests/` or `benchmarks/`, `tests.rs` or `*_tests.rs`, and the items
marked `#[cfg(test)]` or `#[test]`.
