# Debt indexes

## Purpose

`debt.py` prints each tree's debt index from its item files, so that the trees' debt registers
need no hand-kept table, and checks that each item and each register's highest-ID note is
whole. Whoever adds, pays or reviews a debt item runs it by hand; no gate runs the command, but
the gate's tooling route runs its suite, which checks the real trees, when the tool changes. Its
command line and the forms it reads are [`cli.md`](cli.md).

## Ideas

- **An item file:** `D<digits>-<slug>.md` in a tree's `docs/development/debt/`, its first line
  `# D<digits>: <title>`, its fields bold-labelled list lines above its first `## ` heading.
- **An index row:** the item's ID, title, kind, value, size and status. A field's text after its
  first ` (` is the item's own commentary and stays in the item file.
- **The highest-ID note:** a bold line in the register's `README.md` saying the highest ID used,
  so that a paid and deleted item's ID is never reused.
- **Findings before output:** every missing field and every bad note in the trees asked for is
  reported before any index prints; with a finding, no index prints.

## Invariants

- Items are ordered by their number, not their name; trees print in the order skein, smith,
  jig, temper, hearth.
- An item's title line names its own file's ID; reviews and other files are no items.
- The highest-ID note is never below an item's ID.
- The tool reads paths relative to the working directory and writes nothing.

## Edges

- Each tree's `docs/development/debt/README.md` says its index is printed by this tool.
- Reads only the trees' debt directories; nothing reads its output but a person.

## Decisions

- Print the index rather than keep it in the register, so it can't drift from the items.
- Check the highest-ID note, since the item files alone can't show an ID that was used and
  deleted: the branch that adds an item raises the note, so a paid ID isn't handed out again.

## In the code

`debt.py`: `main`. `test_debt.py` builds scratch trees per test and also checks the real trees.

```sh
python3 -I -B tools/debt/debt.py
python3 -I -B tools/debt/test_debt.py
```

## Contracts

- [`cli.md`](cli.md): the command line, its output and the item and note forms it reads.

## Open questions

None.
