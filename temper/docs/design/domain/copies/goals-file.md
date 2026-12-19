Contract: the goals file a chat or its person writes for a milestone exit, `<documents>/goals.md`; the chat's brief, its charter and every writer of the file depend on its form and faults.

# A milestone's goals file

The file a chat cuts a milestone's goals in, `<documents>/goals.md`,
its **goals file**: its form and its faults. `<documents>` is the name
of the chat's documents directory in the run's workspace
([the documents' map](../documents/README.md)). An exit whose start is
a gathering makes a milestone and its goals from it at the accept, the
goals as the chat cut them. One reader, `temper-protocol-ways`'s
`goals`, reads it wherever temper, its fakes or its tests read one, so
that a file means the same to each.

## 1. A milestone's goals

### 1.1 Its form

```
# Goals

## shape: The store's new shape
Budget: 20

Rewrite the store to the shape the draft names.

## reads: Reads of the new shape
After: shape
Budget: 20

The reads the pages draw.
```

- **The file:** UTF-8, at most 16,384 bytes, 1 to 16 goals. Lines
  before the first goal's heading are its own words, never read.
- **A goal's heading:** a line `## NAME: TITLE`, NAME a name as a way's
  tasks' are, unique in the file, TITLE 1 to 120 bytes with no control
  character. A level-two heading begins the next goal; a heading of
  another level is words.
- **Its lines under the heading:** `After: NAME, NAME`, 1 to 16 names
  of goals before it in the file, none twice, and `Budget: AMOUNT`, an
  amount as a start's `--budget` takes it, in either order and each at
  most once, before any of the goal's words. Blank lines under the
  heading, before them, between them and after them, are skipped:
  Markdown's writers put one after a heading by habit, and a goal's
  waits are its milestone's order, so the file reads as its writer
  meant it. A heading, a blank line, `After: shape`, a blank line, then
  words reads as a goal waiting for `shape`, its words from their first
  line.
- **Its words:** from the goal's first line that is neither blank nor
  one of those lines, every line up to the next goal's heading, blank
  lines at either end dropped, at most 4,096 bytes. A line starting
  `After:` or `Budget:` among them is a fault (2), never words: read as
  words, it would leave its goal unordered or unbudgeted with no one
  told. The reader knows no Markdown but the heading, so a fenced block
  is no exception, as a `## ` line in one begins a goal.

### 1.2 The offer

- **Read at each delivery** by the worker, from the documents directory
  as that delivery saves it, where it holds the goals file: the goals,
  or the first fault, ride on the offer push's ask. Nothing stored
  holds a goals file: it is read from the documents at each delivery.
- **Checked at admission,** for an exit whose start is a gathering
  alone: no goals file, ``way `milestone` makes its goals from
  <documents>/goals.md, which you haven't written``; its fault, as the
  reader gives it; a goal with no `Budget:` where the way's `gathers`
  recipe sets no budget, while budgets are on as the delivery is
  admitted, ``<documents>/goals.md:4: goal `reads` gives no `Budget:`,
  and way `milestone` sets none for its goals``, such a goal being kept
  with none while off, budget 0 and no budget line; and a title past 60
  characters, since it is the milestone's name, ``way `milestone` names
  its milestone by your title, at most 60 characters; yours has 72``.
  Each is refused, nothing pushed to the offer, the refusal reaching the
  agent as the delivery's does. For any other exit the goals are not
  read.
- **Kept on the offer** whole, each goal's name, title, waits, budget,
  the line its budget came from (its own or the recipe's), and words.

## 2. Its faults

The first in line order, each `<documents>/goals.md:LINE: WHY`, the
offer refused with it (1.2), so the chat sees the line to fix at its
delivery:

- **The file's,** at line 1: `a goals file holds at most 16,384 bytes`,
  `a goals file is UTF-8`, and ``holds no goal; a goal begins with a
  line `## NAME: TITLE` ``.
- **A heading's:** a level-two heading of another form, ``a goal begins
  with a line `## NAME: TITLE` ``; a NAME that isn't a name, `` `NAME`
  is no name: 1 to 32 lowercase letters, digits and `-`, from a
  letter``; `a goal's title is 1 to 120 bytes with no control
  character`; ``goal name `NAME` is written twice``; `a goals file holds
  at most 16 goals`.
- **Its lines':** ``<documents>/goals.md:9: `After:` names `pages`,
  which no goal before this one is``; ``…`After:` takes 1 to 16 names
  of earlier goals``, for one naming none or more than 16;
  ``…`After:` names `NAME` twice``; ``…`After:` is written twice`` and
  ``…`Budget:` is written twice``; ``…`Budget:` takes an amount with at
  most two decimals, as 130 or 1.25``.
- **Its words':** `a goal's words hold at most 4,096 bytes`, at the line
  that passes them.
- **A misplaced line:** a line starting `After:` or `Budget:` once its
  goal's words have begun, ``<documents>/goals.md:LINE: `After:` goes
  straight under its goal's heading, before its words``, and the same
  naming `Budget:`. This file is refused at its line 3:

  ```
  ## shape: The store's new shape
  Rewrite the store to the shape the draft names.
  Budget: 20
  ```

  ``<documents>/goals.md:3: `Budget:` goes straight under its goal's
  heading, before its words``. A file that read before with such a
  line among a goal's words is refused at its next delivery.
