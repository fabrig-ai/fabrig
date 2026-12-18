Contract: `outward.py`'s command line and output, and the form of `names.txt`; the pre-push check (`tools/pre-pr/pre_pr.py`), the boundary crate's Rust scan (`tests/boundary/`), which must give the same verdict, and whoever edits the list depend on it.

# The outward scan's command line

What the scan is for and why is its map, [`README.md`](README.md).

## Arguments

```sh
python3 -I -B tools/outward/outward.py [--paths0]
```

Run from the scanned repository's root. With no argument it scans the paths `git ls-files -z`
lists there, as the environment gives git its index (`GIT_INDEX_FILE` included). With
`--paths0` it reads NUL-separated paths from standard input instead and scans those. Any other
argument is an error (exit 2). It reads `names.txt` from its own directory, whatever repository
it scans, and writes no file.

## What it scans

Each distinct listed path, in the byte order of the paths, but:

- `tools/outward/names.txt`, `tests/boundary/tests/outward.rs` and
  `tests/boundary/tests/repository/outward.rs`, which spell names;
- a path of at least five `/`-separated components whose second and third are `docs` and
  `plan` (a plan's transient files);
- a binary file: a NUL byte among its first 8,000 bytes.

A symlink's text is its target's path as stored; a regular file's text is its bytes. The text
is cut at each `\n` into lines numbered from 1; a `\r` stays on its line.

## Exit codes

- `0`: no name found; nothing printed.
- `1`: at least one name found; the verdict on standard output.
- `2`: an error, whatever was found: a bad argument, a malformed list, git failing, a path that
  isn't UTF-8, a path that is missing, unreadable, or neither a regular file nor a symlink.

## Output

On exit 1, on standard output, each line ended by `\n`:

```
Files name the lab running fabrig's development (AGENTS.md, 1):
<path>:<line>: <name>
```

one `<path>:<line>: <name>` line for each name found, `<name>` as the line spells it: files in
the byte order of their paths, a file's names in the order of their lines and, on a line, of
their places. The Rust test fails with the same text.

On exit 2, one line on standard error: `outward: <error>`. A malformed list's error is
`names.txt:<line>: malformed entry`.

## `names.txt`

UTF-8 holding ASCII alone, one line each:

- **A comment:** an empty line, or one starting `#`.
- **A name:** `<left> <right> <name>`, each mark one byte with one space after it:
  - `<left>`: `w`, the name's first byte starts the line or follows a byte that is no word
    byte; `-`, nothing asked before it;
  - `<right>`: `w`, the name's last byte ends the line or a byte that is no word byte follows
    it; `-`, nothing asked after it; `d`, one or more ASCII digits follow it, which the match
    takes, with nothing asked after them;
  - `<name>`: the rest of the line, at least one byte of printable ASCII (0x20 to 0x7E), its
    first and last bytes no space, in lower case; it is matched ASCII case-insensitively.

  A word byte is an ASCII letter, an ASCII digit or `_`.
- **Order is the matching's:** at each place on a line, the entries are tried in the list's
  order and the first that matches there, marks met, is found; the scan goes on after its
  bytes and any digits a `d` took. So a longer name is listed before a shorter one it starts
  with, and an entry whose right mark is `d` after every other.
- **Malformed:** any other mark, a missing space, an empty, non-ASCII or upper-case name, or a
  name starting or ending with a space. Both checks refuse it, naming the line.
