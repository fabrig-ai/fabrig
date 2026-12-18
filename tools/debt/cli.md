Contract: `debt.py`'s command line and output, and the item and note forms it reads; whoever writes a tree's debt items or its register's highest-ID note, and whoever reads the index, depend on it.

# The debt index's command line

What the index is for is its map, [`README.md`](README.md).

## Arguments

```sh
python3 -I -B tools/debt/debt.py [TREE]
```

From the repository's root: it reads paths relative to the working directory. TREE is `skein`,
`smith`, `jig`, `temper` or `hearth`; omitted, all five, in that order. More than one argument,
another name, or a tree with no `docs/development/debt/` directory is a usage error.

## Exit codes

- `0`: the indexes printed on standard output.
- `1`: findings, one per line on standard error; no index prints.
- `2`: a usage error: `usage: python3 -I -B tools/debt/debt.py [TREE] (skein smith jig temper hearth)`
  on standard error.

## What it reads

In each tree's `docs/development/debt/`:

- **Items:** each file whose name matches `D[0-9]+-.*\.md`, ordered by the number after `D`.
  The text above its first line starting `## ` is its header:
  - its first line, `# <ID>: <title>`, ID the file name's part before its first `-`;
  - its fields, each a line `- **<Field>:**<text>` with Field `Kind`, `Value`, `Size` or
    `Status`; the first such line counts, and its text is cut at its first ` (` and trimmed.
- **The highest-ID note:** a line of the directory's `README.md` matching
  `- **The highest ID used is D<digits>.**`, optionally followed by a space and any text.

## Findings

On standard error, one line each, every tree asked for read first:

- `<path>: no <field>`, field `title`, `kind`, `value`, `size` or `status`, where the item's
  title line doesn't match or a field is missing or empty;
- `<readme>: no highest ID`, where the note is missing (or the `README.md` is);
- `<readme>: highest ID <note> is below <ID>`, where an item's number is above the note's.

## Output

For each tree, separated by a blank line:

```
## <tree>

| ID | title | kind | value | size | status |
|---|---|---|---|---|---|
| <ID> | <title> | <kind> | <value> | <size> | <status> |
```

with one row per item, in their order.
