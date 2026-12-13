# A milestone's goals file

The file a chat cuts a milestone's goals in, `<documents>/goals.md`,
its **goals file**: its form, its faults, and its reader's tests.
`<documents>` is the name of the chat's documents directory in the
run's workspace (`../documents/README.md`, 3). An exit whose start is a
gathering makes a milestone and its goals from it at the accept, the
goals as the chat cut them (`offers.md`, 3.3; `../../draft/one-door.md`,
5). One reader of temper's ways crate reads it, wherever temper, its
fakes or its tests read one, so that a file means the same to each.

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
  tasks' are (`../../protocol/temper-dir.md`, 4), unique in the file,
  TITLE 1 to 120 bytes with no control character. A level-two heading
  begins the next goal; a heading of another level is words.
- **Its lines under the heading:** `After: NAME, NAME`, 1 to 16 names
  of goals before it in the file, none twice, and `Budget: AMOUNT`, an
  amount as a start's `--budget` takes it
  (`../../client/ctl/areas-goals.md`), in either order and each at most
  once, before any of the goal's words. Blank lines under the heading,
  before them, between them and after them, are skipped: Markdown's
  writers put one after a heading by habit, and a goal's waits are its
  milestone's order, so the file reads as its writer meant it. A
  heading, a blank line, `After: shape`, a blank line, then words reads
  as a goal waiting for `shape`, its words from their first line.
- **Its words:** from the goal's first line that is neither blank nor
  one of those lines, every line up to the next goal's heading, blank
  lines at either end dropped, at most 4,096 bytes. A line starting
  `After:` or `Budget:` among them is a fault (2), never words: read as
  words, it would leave its goal unordered or unbudgeted with no one
  told. The reader knows no Markdown but the heading, so a fenced block
  is no exception, as a `## ` line in one begins a goal.

### 1.2 The offer

- **Read at each delivery** by the worker, from the documents directory
  as that delivery saves it (`../documents/README.md`, 4), where it
  holds the goals file: the goals, or the first fault, ride on the offer
  push's ask beside the finish relation (`offers.md`, 2, *How the host
  hears it*). The chat's assignment carries what an older worker's
  layout can't keep, so its run waits for a worker that reads them
  (`README.md`, 7).
- **Checked at admission,** for an exit whose start is a gathering
  alone, after its exit is read (`offers.md`, 2, *Its exit, at
  admission*): no goals file, ``way `milestone` makes its goals from
  <documents>/goals.md, which you haven't written``; its fault, as the
  reader gives it; a goal with no `Budget:` where the way's `gathers`
  recipe sets no budget, while budgets are on as the delivery is
  admitted, ``<documents>/goals.md:4: goal `reads` gives no `Budget:`,
  and way `milestone` sets none for its goals``, such a goal being kept
  with none while off, budget 0 and no budget line; and a title past 60
  characters, since it is the milestone's name (`../milestones.md`, 3),
  ``way `milestone` names its milestone by your title, at most 60
  characters; yours has 72``. Each is refused, nothing pushed to the
  offer, the refusal reaching the agent as the delivery's does. For any
  other exit the goals are not read.
- **Kept on the offer** whole, each goal's name, title, waits, budget,
  the line its budget came from (its own or the recipe's), and words.

## 2. Its faults

The first in line order, each `<documents>/goals.md:LINE: WHY`, the
offer refused with it (1.2, *Checked at admission*), so the chat sees
the line to fix at its delivery:

- **The file's:** ``<documents>/goals.md:1: holds no goal; a goal
  begins with a line `## NAME: TITLE` ``, a file that isn't UTF-8 or
  passes its bytes.
- **A heading's:** a level-two heading of another form, a NAME that
  isn't a name, a title outside its bounds, a name twice, a seventeenth
  goal.
- **Its lines':** ``<documents>/goals.md:9: `After:` names `pages`,
  which no goal before this one is``, an `After:` naming none, more than
  16 or one twice, a budget that isn't an amount, either line written
  twice.
- **Its words':** words past their bytes, at the line that passes them.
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
  heading, before its words``. A file that read before with such a line
  among a goal's words is refused at its next delivery: nothing stored
  holds a goals file, which is read from the documents at each one.

## 3. Testing

Focused, in temper's ways crate's own tests, with fuzzy where it says.

- **Its form:** the example's goals in order, with their heading lines;
  a heading, a blank line, `After:`, a blank line, then words, read with
  its wait and its words from their first line; `Budget:` and `After:`
  apart by blank lines, both read; several goals each with a blank line
  before its `After:`, every wait read; each bound at its limit.
- **Its faults:** each of 2 with its line, the first in line order; one
  past each bound; words, then an `After:` line, and words, then a
  `Budget:` line, each refused at that line.
- **Fuzzy:** any file within the bounds, blank lines or none under each
  heading and between its lines, read to the goals it describes, the
  same twice.

## 4. Later

- **A goal's waits drawn** in the offer, `temper ctl milestone show` and
  the terminal, so a person sees the order a milestone will keep before
  and after accepting it: a step of its own.
- **Further steering of its milestone's goals:** words to one, a
  question held until one lands, and a dependency amended are part of
  the chat's steering (`../milestones.md`, 5). Any wider reach is the
  user's to decide.
