Contract: `citations.py`'s command line, output and list files; the pre-push check (`tools/pre-pr/pre_pr.py`), the landing's gate (`.forgejo/scripts/gate_scope.py`, `gate_log.py`) and each tree's conversion depend on it.

# The citation check's command line

What `citations.py` reads and why is its map, [`README.md`](README.md).

## Arguments

```sh
python3 -I -B tools/citations/citations.py --all [--head REV]
```

Run from the repository root. `--all` is required; it checks every file the check reads at the
commit REV, `HEAD` when `--head` is absent. Any other argument, a missing `--all`, or `--head`
without a revision is a usage error.

## Exit codes

- `0`: no finding.
- `1`: at least one finding.
- `2`: a usage error (the usage text on stderr), a malformed `allow.txt`, a `converted.txt` line
  that names no tree, or a git failure such as an unknown revision.

## Output

On stdout, one line per finding, broken paths first, sorted by file and line:

- `PATH:LINE: path TOKEN (HOW): CONTEXT`: the file PATH cites TOKEN, at its line LINE, and
  TOKEN is no tracked file. In an `unbuilt.md` only a Markdown link's target is a citation;
  elsewhere a bare or backticked `.md` path is one too. HOW names the reading that failed (`rel-dead`, `cross-dead`,
  `outside` for another repository's document, and the like); CONTEXT is the text around it.
- `PATH: size N bytes, over its B-byte map budget: split the area along its concepts (DESIGN.md)`:
  the map PATH holds N bytes, over its budget B (16,384 for a tree's map, 8,192 for an area's).

On stderr, lines starting `citations: `, which the landing's log shows:

- `citations: N broken in REV`, always, REV as given;
- `citations: N maps over their budget`, when any is;
- `citations: DETAIL`, before exit 2 for a list file or git failure.

After a broken path, stderr also says to fix each citation or list it in `allow.txt`.

## `allow.txt`

Excuses a finding a read file must keep, such as a name quoted as data. One line each:
`FILE TARGET # reason`. FILE is a glob (`fnmatch`, where `*` crosses `/`) matched against the
finding's PATH; TARGET is its TOKEN as printed, or `*` for every token. The reason is required.
Blank lines and lines starting `#` are comments. It excuses broken paths only, never a budget.

## `converted.txt`

The trees whose `docs/design/` holds maps: one tree name per line (`temper`, `smith`, `skein`,
`jig` or `hearth`), with `#` starting a comment and blank lines ignored. For a listed tree the
check reads each `README.md` under its `docs/design/` and holds it to its budget, unless its
first line starts `Contract:`. Both files are read from the checked commit.
