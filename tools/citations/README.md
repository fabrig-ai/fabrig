# Citations

## Purpose

`citations.py` keeps the design's lasting documents honest about the repository: each path a
map, a contract, an `unbuilt.md` or skein's foundation cites must exist, and each converted
tree's maps must stay within their budgets (`DESIGN.md`). The pre-push check and the landing's
gate run it; an agent runs it before pushing a document. Its command line is
[`cli.md`](cli.md).

## Ideas

- **The read set:** the files whose citations last. Each tracked Markdown file whose first line
  starts `Contract:`, wherever it is; each tracked `unbuilt.md`; everything under
  `skein/docs/foundation/`; and each `README.md` under the `docs/design/` of a tree that
  `converted.txt` lists. Nothing else is read: old documents, drafts, status files, code and
  its comments may cite what they like.
- **A cited path:** a Markdown link's target, or a path ending `.md` in the prose (backticked or
  bare), outside fenced code. It resolves against the citing file's directory, the repository
  root, the citing tree's `docs/design/`, `docs/` and root, and, failing those, by path suffix
  among the tracked Markdown: the same tree's `docs/` first, then the foundation, then any.
  Any tracked file may be a target; a link's query or anchor is ignored, as are URLs and
  anchors within the file.
- **An `unbuilt.md` is read for its links alone:** each line names its source document by
  name, and that source may be a draft its conversion deleted, so a bare or backticked `.md`
  path there is no citation (`DESIGN.md`); a link's target must still exist.
- **An owner:** "temper's `x.md`" resolves in temper's `docs/design/`, then its `docs/` and
  root; an "its" before a path takes the nearest owner named in the same sentence.
- **Another repository's document** ("the probe repository's `docs/a.md`") is refused, even
  where a file of that name exists here.
- **The converted list,** `converted.txt`: the trees whose `docs/design/` holds maps. A tree's
  conversion adds its tree, and from then on its maps are read and budgeted.
- **The budget:** in a listed tree, its `docs/design/README.md` stays at most 16,384 bytes and
  each area's `README.md` below it at most 8,192. A contract has no budget.
- **The excuse list,** `allow.txt`: what a read file must cite as it is, a name quoted as data
  or an example, one line each with its reason.

## Invariants

- The check reads a committed tree (`git archive`), never the working tree: commit first.
- The full run (`--all`) reports nothing on main; a finding fails the delivery and the landing.
- A finding is a path or a budget, never a section: maps cite no section numbers, so nothing
  ties a document's numbering to another's.
- A file under a listed tree that is no map's `README.md` isn't budgeted; a map that won't fit
  is an area to split, not text to cut.

## Edges

- Reads `DESIGN.md`'s rules: what a map, a contract and `unbuilt.md` are, and the budgets.
- The pre-push check's citation step (`tools/pre-pr/pre_pr.py`) runs `--all --head TREE` on
  each delivery's snapshot; the landing's gate (`.forgejo/scripts/gate_scope.py`) runs `--all`
  when a change touches Markdown, and its log (`gate_log.py`) shows the `citations:` lines.
- Each tree's conversion edits `converted.txt`, and may add lines to `allow.txt`.

## Decisions

- Read only what lasts: old documents are background until their tree is converted, so a
  change that deletes or renumbers one is never refused for what another old one cites.
- No section check: maps link to maps and files that last, never to a section number.
- No base comparison: with a small read set the count stays at zero, so the full run is the
  whole check; the branch mode, the 48 KB mark and the per-tree status pages are gone.
- The budget follows the map's role, not a document's size: other design files aren't held.
- Keep the old path reader (links, backticked paths, relative paths, owners) so that what read
  well before reads the same.

## In the code

`citations.py`: `read_set` (what is read), `broken_paths` and `resolve` (the path reader),
`map_budget` (the budgets), `main` (the command line). `test_citations.py` builds a small
repository per test.

```sh
python3 -I -B tools/citations/citations.py --all
python3 -I -B tools/citations/test_citations.py
```

## Contracts

- [`cli.md`](cli.md): the command line, its output and its list files' forms.

## Open questions

None.
