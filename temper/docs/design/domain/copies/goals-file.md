# A milestone's goals file

The file a chat cuts a milestone's goals in, `<documents>/goals.md`,
its **goals file**: its form, its faults, and its reader's tests.
`<documents>` is the name of the chat's documents directory in the
run's workspace (`../documents/README.md`, 3). An exit whose start is a
gathering makes a milestone and its goals from it at the accept, the
goals as the chat cut them (`offers.md`, 2.1 and 3.3;
`../../draft/one-door.md`, 5): where it is read, checked and kept is
`offers.md`, 2.1. One reader of temper's ways crate reads it, wherever
temper, its fakes or its tests read one, so that a file means the same
to each.

## 1. Its form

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

## 2. Its faults

The first in line order, each `<documents>/goals.md:LINE: WHY`, the
offer refused with it (`offers.md`, 2.1, *Checked at admission*), so the
chat sees the line to fix at its delivery:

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
- **What a chat may do to its milestone's goals** once made: words to
  one, a question held until one lands, a dependency amended. The
  user's to decide.
