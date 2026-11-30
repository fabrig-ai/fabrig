# Citations

`citations.py` checks the citations the design relies on (AGENTS.md, 6): Markdown links and
`x.md` paths, sections ("`x.md`, 5.3", "section N.N") against the cited document's numbered
headings, and a status file's labels ("**Not yet:** 3.2:") against its document. It also holds
design documents under the size limit and the 48 KB mark, and each tree's `STATUS.md` to its
fixed page. `status.py`, beside it, rolls up the status files and prints that page (below).
`move.py` moves documents and sections from a map, and `replay.py` replays the maps each side
of a merge added on the other side, so that edits follow the moves (below).

```sh
python3 -I -B tools/citations/citations.py --base origin/main   # a branch: nothing new broken
python3 -I -B tools/citations/citations.py --all                # every broken citation
python3 -I -B tools/citations/citations.py --all --mark-base BASE   # and the mark since BASE
python3 -I -B tools/citations/test_citations.py
```

- **A branch's check** (`--base`) fails when HEAD has a broken citation that the base lacks,
  counted per file and target with renames mapped. Removing or renumbering a section that
  another file cites fails too, at the citing file: whoever removes or moves a section fixes its
  citations.
- **The full run** (`--all`) lists every broken citation; the count is to stay at zero. The
  landing's gate and the delivery check run it.
- Both read committed trees through `git archive`: commit before checking.
- **What is read:** every tree's `docs/`, the Markdown under `temper/crates/temper-docs/` (temper's
  help pages and reference example, which that crate compiles in and exports:
  `temper/docs/design/draft/archive/own-files.md`, 3.2) and `temper/crates/temper-qa-tool/setups/`
  (`temper/docs/design/testing/qa/kinds.md`, 7), the root `DESIGN.md`, Markdown under `tools/`,
  every `AGENTS.md` and `CLAUDE.md`, and the comments of `.rs .py .sh .toml .js` files.
  Paths may lead up any number of directories (`../../a.md`);
  Markdown links may name any tracked file, with a query or anchor ignored when resolving it.
  Sections after a path include possessives followed by a comma or "section"
  ("`x.md`'s, 6.2", "`x.md`'s section 15") and parentheses ("`x.md` (section 10 is ...)").
  An "its" before a path inherits the nearest explicit tree owner in the same sentence.
  Opening parentheses keep an explicit owner only directly after its possessive
  ("skein's (`forge/README.md`, section 5)"); intervening words end that ownership at "(".
  A list item's bold heading path ("- **`x.md`:**", "6. **x.md:**") is also a target for bare
  sections throughout the item. Strings in code are test data, not citations. Left out:
  everything under a tree's `docs/plan/`, whatever its extension (a runner's records of a
  change: a task spec cites what its task deletes), and
  `docs/development/` files dated in their name, which describe the tree at their date.
- **Another repository's documents:** a citation of one ("the probe repository's
  `docs/a.md`") is refused: a finding (`outside`) even where a file of that name exists
  here.
- **A moved section:** a section whose own text, between its heading and the next heading, is
  one line naming where it went, and whose subsections are each moved too, holds no text to
  cite (`DESIGN.md`, 5). That line starts with `Moved to ` and a Markdown link to the file
  the text went to, followed by `, section N` where it went to a section of that file, and
  by a full stop alone where the section became that document. A citation of it is refused as a missing section is, as a
  finding of its own kind, `moved`, that says where the text went: `PATH:LINE: moved TARGET
  (moved to DEST, section N): CONTEXT`, or `(moved to DEST)` where the line names no
  section. TARGET is what the missing section's finding would print; DEST is the line's
  first link, from the repository root, and N the number after it. Every reading of a
  section counts: a path's section, a bare section, a status file's label. A section that
  holds any other text, or a subsection that isn't moved, isn't moved. Its kind being its own,
  removing a moved section that something still cites fails the gate as a missing section.
  Point the citation at DEST; the next split removes the line and its heading.
- **Not citations:** dates or counts ("`x.md`, 21 places") after a path,
  a possessive followed by a bare number ("x.md's 32 bytes"), and RFC sections
  ("RFC 6749, section 5.1", "RFC 9500's `testRSA2048` (section 2.1)", with a code span or
  at most two words before the parenthesis). Bare sections after "its", "their", "that" or
  "this" are skipped regardless of case. A status file that says "By step" before its first
  numbered label has step labels: its labels are left unchecked, while its citations are checked.
- **The size limit:** in the trees `sized.txt` lists, a Markdown file under `docs/design/` over
  64 KiB (`LIMIT`) fails `--all`, and fails `--base` when it crossed the limit or grew while
  over it, renames mapped (`DESIGN.md`, 5). A tree is listed once its layout keeps every file
  under the limit. Its line reads `PATH: size N bytes, over the 65,536-byte limit: split it
  along its concepts, each piece under 40 KB (DESIGN.md, 5); don't cut text to fit`.
- **The mark:** where the check has a base, `--base`'s or `--mark-base`'s, the same files also
  fail when they cross the 48 KiB mark (`MARK`, 49,152 bytes): at or under it at the base and
  over it at the head, the base's sizes mapped through renames as the limit's are, a file the
  base lacks counting as at or under it. Held to the limit alone, for now, so that no work in
  flight is refused for what it didn't do: a file already over the mark at the base, anything
  under a tree's `docs/design/draft/`, and status, notes and execution files (`*.status.md`,
  `*.notes.md`, `*.execution.md`). A file the limit fails gets the limit's line alone. The
  mark's line reads `PATH: size N bytes, past the 49,152-byte mark, at or under it at BASE:
  split it along its concepts with tools/citations/move.py, each piece under 40 KB, or put a
  new concept in a document of its own (DESIGN.md, 5); don't cut text to fit. A split is a
  design edit, so an agent that may not edit design asks the goal's designer or coordinator
  for it`, BASE as given. `--mark-base` goes with `--all` alone, and with `--base` it is a
  usage error. `tools/pre-pr` gives it the check's base, at a change's delivery and at the
  goal's close (`tools/pre-pr/design.md`, 4, check 5). With `--all --mark-base`, the checker
  reads the base's trees, not its archive. It reads base sizes only for changed files the mark
  could refuse at the head, looking for renames only if a candidate's path is absent. It fetches
  nothing. If a base size can't be read, as when a blob-less checkout lacks the base blob, the
  file is held to the limit alone, with the warning
  `citations: <path>: its size at <base> isn't in this checkout; held to the limit alone`.
  The landing's gate (`.forgejo/scripts/gate_scope.py`) runs `--all` with no base, and so holds
  the limit alone, as does any check run without one. A merge whose two sides add up past the
  mark fails when checked with a readable base size: at the merge's own delivery, against the
  branch's head before it, or at the goal's close. Nothing fails at an opening past 8 KB, nor
  at the mark with no base: `status.py` lists those files.
- **The fixed page:** in the trees `sized.txt` lists, a tree's `docs/design/STATUS.md` whose
  text isn't, byte for byte, the page `status.py --page TREE` prints fails `--all`, and fails
  the gate whatever the base's page holds, with the line `PATH: STATUS.md is a fixed page
  (DESIGN.md, 4): put the gap in its document's status file`. Only those five paths: the
  mockups' `STATUS.md` (`temper/docs/design/client/web/mockups/`) keeps its own rules, and a
  tree with no page fails nothing here. The checker takes the page from `status.py`'s
  `page(tree)`, the file beside it loaded by path, since `-I` keeps the script's directory off
  `sys.path`.
- **`allow.txt`** excuses what must stay as it is, one line each: `FILE TARGET # reason`, FILE a
  glob and TARGET as the checker prints it, or `*` for every target.
- Exit 0 clean, 1 findings, 2 usage, a malformed `allow.txt` or a git failure.

## The status roll-up and the page

`status.py` reads the status files of a committed tree and rolls them up, and prints each
tree's fixed `docs/design/STATUS.md` (`temper/docs/design/draft/design-upkeep.md`, 3.1 and
3.2). It writes nothing, and no gate runs the roll-up.

```sh
python3 -I -B tools/citations/status.py [--head REV] [TREE...]   # the roll-up, every tree when none is named
python3 -I -B tools/citations/status.py --page TREE              # the tree's fixed page
python3 -I -B tools/citations/test_status.py
```

- **What it reads:** every tracked `*.status.md` under each named tree's `docs/design/`, at
  REV (`HEAD` by default), through `git archive` as the checker does. A status file under
  `docs/design/draft/`, `draft/archive/` included, is a draft's; any other is a design
  document's. `--page` reads nothing and needs no repository.
- **The opening:** the first line that isn't blank is a heading (`# `), and the next paragraph
  starts with a date, `YYYY-MM-DD` (`DESIGN.md`, 2). The heading and that paragraph open the
  file; its text is what follows them, and its date is that one.
- **Labels:** `**Not yet:**`, `**Departs:**`, `**Design lags:**`, `**Design departs:**` and
  `**Open:**`, each at the start of a line, after any indent and a list marker `- `. A label's
  text runs from it to the next label or to the end of the file, its bullets included. Other
  bold words (`**Later:**`) are text. Text before the first label holds no entry and leaves
  the file read. A design document's status may use any of the five: goals record there where
  the design departs from a request or a mockup, as **Design departs**.
- **Entries:** in a label's text, each section label counts one entry: a section number, or a
  list of them as the checker reads a status label (`3.2:`, `3.2 and 4:`, `5, 6:`), with its
  colon, at the start of the text, at the start of a line or list item, or after a sentence's
  end (`. `). A text with no section label counts one entry, and none if it reads "none",
  whatever its case, a final full stop aside.
- **In flight:** a **Not yet** entry whose text, to the next section label or the end of its
  label's text, ends with a tag `[in flight: TEXT]`, as `tools/close/README.md` reads one: after
  the tag only sentence punctuation and spaces.
- **Done:** it has labels and none has an entry, or it has none and its text reads "No gap."
  alone, as `close` leaves a file whose last entry it settles (`tools/close/README.md`). A
  draft's status is also done when no label but **Design
  departs** has an entry, so when its **Design lags** and **Open** read none: departures
  record what the design does instead, and nothing closes them, since goals leave a draft's
  text as it is (`temper/docs/design/draft/design-upkeep.md`, 2.5 and 3.2). A design
  document's status is done only as the first sentence says, whatever its labels.
- **Archived:** a status file under `docs/design/draft/archive/` counts no entry, neither in
  the open entries nor as a line of a status file with an open entry: its draft has gone.
  It is still read, and listed as unread when it is in neither form.
- **Unread:** a file without the opening, or with no label and any text but "No gap.", an
  empty text included: a status that says nothing. It is listed as unread, never as done, and
  counts no entry.
- **What it prints,** for each tree in the order named, or `temper`, `smith`, `skein`, `jig`,
  `hearth` when none is named, with a blank line between trees. Paths are from the repository
  root and sorted bytewise; a list with nothing in it prints `- none`; counts are plain and
  bytes take thousands separators.

  ```
  # temper

  Open entries: 812 Not yet (14 in flight), 181 Departs, 97 Design lags, 256 Design departs, 108 Open.

  Status files with an open entry:
  - temper/docs/design/domain/landing.status.md, 2026-11-20: 3 Not yet (1 in flight), 1 Departs

  Over the mark, 49,152 bytes, largest first:
  - temper/docs/design/domain/landing.md: 65,526 bytes

  Openings over 8,192 bytes, largest first:
  - temper/docs/design/testing/process-tier.md: 46,132 bytes

  Drafts done, outside draft/archive/:
  - temper/docs/design/draft/archive/flake-regate.md

  Unread status files:
  - temper/docs/design/draft/archive/cli-c8-tools.status.md
  ```

  - **Open entries:** the tree's entries by label, every label shown, zeros too, with the
    **Not yet** entries in flight; none from `draft/archive/`.
  - **A status file's line:** each file with an entry, outside `draft/archive/`, with its date
    and its labels that have entries, in the order above; "(N in flight)" only where N isn't 0.
  - **Over the mark:** every Markdown file under the tree's `docs/design/` over 49,152 bytes
    (`DESIGN.md`, 5), status files and `draft/archive/` included, largest first, then by path.
  - **Openings over 8,192 bytes:** every Markdown file under the tree's `docs/design/` whose
    opening is over 8,192 bytes, giving the opening's bytes, largest opening first, then by
    path (`DESIGN.md`, 5; `design-upkeep.md`, 4.1). A file's opening is its bytes before the
    first line that starts with `## ` and a digit, a numbered section's heading, in a code
    fence or not; all its bytes where it has no such line. Status files, notes files and
    execution files (`*.status.md`, `*.notes.md`, `*.execution.md`) are left out, not read
    for an opening; `draft/archive/` is included, as over the mark. A page generated from a
    table is left out too: one whose first line that isn't blank, after its title heading,
    starts with `Generated from `, as the CLI pages `skein-shell`'s reference renderer writes
    do. Its text is its renderer's, and no goal numbers it by hand (`design-upkeep.md`, 3.2).
    It is still listed over the mark.
  - **Drafts done:** each draft whose status file is done, outside `draft/archive/`, named by
    the draft's own path (`DESIGN.md`, 4); a draft's notes file and execution file are never drafts.
  - **Unread status files.**
- **The page,** printed by `--page TREE` and returned by `page(tree)`, TREE one of the five:
  the text below, less the two spaces that indent it here, with `TREE` replaced by the tree's
  name, ending in one newline. It changes only with this rule (`DESIGN.md`, 4): its summary of
  what's due stays as written, though the roll-up also lists the long openings and counts a
  draft with only departures left as done.

  ```
  # Status

  The status of each of TREE's design documents and drafts is beside it,
  as `<name>.status.md`: where the code lags or departs from a design
  document (**Not yet**, **Departs**), and where the design lags or
  departs from a draft (**Design lags**, **Design departs**, **Open**),
  as `DESIGN.md`, 2, says. A gap goes in its document's status file,
  never on this page.

  To roll them up, from the repository root:

      python3 -I -B tools/citations/status.py TREE

  It prints the open entries by label, a line for each status file with
  an open entry, and what's due: the files over 48 KB, largest first, the
  drafts whose status records no gap, and the status files it can't read.

  This page is fixed: `python3 -I -B tools/citations/status.py --page TREE`
  prints it, and the citation checker refuses any other text
  (`DESIGN.md`, 4).
  ```
- **Exit** 0 when it printed, 2 for a usage error (a tree that isn't one of the five, `--page`
  without exactly one tree) or a git failure. It uses Python's standard library alone.
- **Its tests,** `test_status.py`, are a table of small committed trees, each with its expected
  output, as `test_citations.py` builds its repositories.

## Moving documents and sections

`move.py` applies a map to the clean working tree, rewrites citations using the checker's
readings, and stages every change. Run it from the repository root:

```sh
python3 -I -B tools/citations/move.py MOVE_MAP --dry-run
python3 -I -B tools/citations/move.py MOVE_MAP
python3 -I -B tools/citations/test_move.py
```

The map has one move per line; blank lines and `#` comments are ignored. All sources refer
to the tree before the move, so swaps and nested moves apply together:

```text
skein/docs/design/forge-client.md -> skein/docs/design/forge/client.md
skein/docs/design/examples/ -> skein/docs/design/forge/examples/
skein/docs/design/forge/README.md 5 -> skein/docs/design/forge/markers.md 1
title skein/docs/design/forge/markers.md: Keys' markers
skein/docs/design/forge/README.md 6 -> skein/docs/design/forge/decisions.md
title skein/docs/design/forge/decisions.md: Decisions
skein/docs/design/forge.md -> skein/docs/design/forge/README.md
renumber skein/docs/design/forge.md
renumber skein/docs/design/forge/markers.md
heading skein/docs/design/forge/markers.md 1: The markers
```

- **Documents** carry their status and execution files. **Directories** carry every tracked
  file, including assets. Moves use `git mv`.
- **Sections** carry their subsections and unnumbered headings. The most specific source
  wins; an explicit subsection move overrides its parent's move. The destination number
  sets the heading levels and subsection prefixes. Sections are inserted in number order;
  other numbers stay as they are. A section destination without a number makes that section
  the whole created document: its opening text becomes the preamble, its own heading goes,
  and its subsections are promoted to sections. Citations of the section become document
  citations. This form requires a created destination and its title.
- **A whole tree fits one map.** Section entries apply before a document entry for the same
  source; the rest of the document and its companions then follow the document entry.
  A `renumber` entry, naming the source before the move, numbers its remaining top-level
  sections consecutively, with their subsections, citations and status labels following.
  It can also name a created document: numbering applies after all sections arrive.
  A promoted section and explicitly numbered sections can share a created document.
- **Headings** can be retitled with `heading PATH N: TEXT`. The path must be a created
  document and N its number after section placement, before renumbering. Links' anchors
  follow both the title and the final number. Every text file written ends with one newline.
- **New documents** made from sections require a `title` entry. Sources and destinations must
  be where the checker reads documents: under one of the five trees' `docs/`, or under
  `temper/crates/temper-docs/` or `temper/crates/temper-qa-tool/setups/` (above).
  Missing sources, duplicate destinations and occupied
  destinations that are not moved away are errors. All map errors are listed before any
  change; an exception during application rolls back the operation. Document destinations
  must end in `.md`. A tree with tracked changes is refused. A map comment begins at the
  start of a line or after whitespace, so a title can contain `C#`.
- **Citations** keep their path style where it resolves to the final target. Relative paths
  in moved text are rebased, section numbers follow their targets, and links follow heading
  anchors. The fallback order is a relative path within the same tree, a code comment's
  tree-relative path, then a root path. Cross-tree owner forms keep their owner; other
  cross-tree paths use the root. Ranges (`to`, `–`, `-`) expand from the source headings,
  including their middle members. Lists and ranges split by destination in their original
  order, then compress within each destination without adding headings.
- **Own dotted numbers** in design Markdown also follow their original headings: `(6.7)`,
  `6.6 to 6.9`, `12.2 and 12.8`, and `4.6's`. Literals, link targets, URLs, versions, dates
  and quantities are excluded. A number that crosses documents gains a path; one that
  stays local keeps its bare form. Single bare numbers still require `section`. The summary
  counts rewritten bare numbers separately. Status prose uses its companion document's
  headings, and capitalized section references follow the map too. These extra readings
  do not change the gate.
- **Ambiguous bare sections** choose the sentence's antecedent when its path is possessive
  and at most two words intervene before the section reference; otherwise they choose the
  citing document. The report lists each decision whose candidates map differently, and
  the final check verifies the chosen reading. Other ambiguities remain listed for review.
- **Code strings and other tracked text** follow the same path and section map when they
  contain a citation-shaped path followed by section numbers. The mover reads physical
  literals without evaluating escapes or interpolation, and reports each changed line under
  **Rewrote in code strings**, with its Cargo package when present. Message expectations
  and text fixtures follow the same rules. Run `cargo test -p` for each affected package.
  Runtime paths, interpolated paths and document paths used to read files remain listed
  under **By hand** when they are not citation-shaped.
- **Status entries** follow their labels into created documents. Each created document gets
  a dated UTC status header, today's or the one `--date YYYY-MM-DD` gives, and `No gap.`
  when it receives no entry. An emptied source
  status gets `No gap.` too. Split entries copy their full text, keeping only each
  destination's labels; whole-document gaps follow every extracted part. Each moved or
  split entry is listed once for review and trimming.
- **By hand** lists ambiguous sections whose candidates need different rewrites, grammar
  that cannot be split mechanically, allow-list globs, and moved names outside citations.
  A shadowed suffix name without sections keeps its prose token and is listed with its
  new resolution. With sections it gains an explicit owner or resolving root path.
  Backticked link labels, including status-index document names,
  follow their links. Reports name final files and lines, with code and configuration
  first. Plans and dated development records stay unchanged and unlisted.
- **Exceptions follow** what they excuse (`design-upkeep.md`, 4.2). An `allow.txt` line's
  exact FILE follows its document's move, and its TARGET's path and section follow their
  targets. Where a section move takes text holding a finding the line excuses from FILE to
  another file, the line follows it there: FILE becomes that file where none of the excused
  findings stays in FILE, and otherwise the line stays and a line for each new file follows
  it, with the same TARGET and reason. TARGET `*` follows the same way. Nothing is dropped,
  and each changed line counts as a rewritten citation. A glob FILE stays as written, listed
  under **By hand** where it matches a moved document or where an excused finding moves to a
  file it doesn't match.
- **The final check** re-reads citations in the resulting tree with the checker's reader,
  and checks each original region against its mapped headings or document. Bare-number
  readings count too. An ambiguous reading may keep a permitted original candidate, but
  may not gain a different heading. A mismatch appears under **Wrong**, showing its final
  text, reading and expected reading. Exit 1 leaves the changes applied and staged: repair
  them before committing. Exit 0 means the map was applied and the readings agree; 2 means
  a map error or a git failure. The mover never commits.
- **Dry runs** perform the same final check in a temporary copy and print the same report,
  without changing the working tree or index. Review the staged changes and By hand list,
  repair those items, commit, then run the citation gate before pushing.

## Replaying moves at a merge

A split moves sections another branch may still edit. Before each merge temper makes for a
goal, a merge job's, the repository's `.temper/hooks/pre-merge` runs `replay.py`, which
applies each side's new maps to the other side, so that git's merge carries an edit to where
its section went (`temper/docs/design/draft/design-upkeep.md`, 4.5). The hook's contract is
temper's (`temper/docs/design/protocol/tooling.md`, 4.3): it is given the merge's request,
gives three trees or nothing, and temper merges what it gives.

- **Off since 2026-11-30:** the hook is kept as `tools/citations/pre-merge`, outside
  `.temper/hooks/`, so no merge job runs it, and a moved section's edit is carried by hand at a
  merge again, as before the replay. Before the hook, the worker fetches every file of the
  commit merged in and of the merge base, and that fetch failed when the forge left out files
  reachable from commits the worker holds, holding merge jobs up to 12 minutes. With no hook
  the worker fetches nothing more than for any merge. Moving the file back to
  `.temper/hooks/pre-merge`, and `HOOK` in `test_replay.py` with it, turns it on again.

```sh
python3 -I -B tools/citations/test_replay.py
```

- **The sides** are the head merged into and the commit merged in, the request's `head` and
  `base`. Their merge base is git's (`git merge-base --all`); with none, or more than one,
  the replay gives nothing.
- **A side's new maps** are the files `tools/citations/maps/*.map` its tip has and the merge
  base hasn't, in the order its history added them, the earliest first (`git log --reverse
  --topo-order --diff-filter=A`, from the merge base to the side's tip, without rename
  detection), each read from the side's tip. A map with no entry, only blank lines and
  comments, moves nothing and is passed over. A map both sides added is applied to neither:
  each side holds its moves already, and git's merge takes a move both made as one. Where
  neither side has a new map, there is nothing to replay, and the replay gives nothing.
- **Three trees:** the head's with the commit merged in's maps applied; the commit merged
  in's with the head's maps applied; and the merge base's with both sides' maps applied, the
  commit merged in's first, then the head's. A side with no new map leaves the other side's
  tree as it is.
- **Each map with `move.py`,** the head's own copy beside `replay.py`, on a clean scratch
  tree of the commit, a detached worktree of the checkout removed once done: one map at a
  time, its staged result committed in the scratch before the next, and the last index
  written as the tree (`git write-tree`). Each map is applied with `--date`, the UTC date of
  the commit that added it to its side, so a status file it makes carries the date the split
  gave it whichever day the replay runs. The scratch reads only what the checkout holds:
  its git fetches nothing, and the checkout's work tree, index, HEAD and references stay as
  the hook was given them.
- **A map that doesn't apply** leaves the merge untouched: `move.py` exiting other than 0 on
  it, as for a source the other side moved or renumbered, or readings it finds **Wrong**. The
  replay then gives nothing, and its words name the map and the tree, as
  `tools/citations/maps/x.map doesn't apply to the head: ...`, with `move.py`'s first line of
  error. A **By hand** list doesn't stop a map: what it lists is left to the merge's checks,
  as any change's citations are.
- **Its words** go first in the merge job's result, within its bound: what it replayed, each
  map and the tree it went to, as `replayed tools/citations/maps/a.map on the head`, naming
  how many it leaves out where they don't fit; or why it gave nothing, as `no new maps`.
- **Deterministic:** the same head and base give the same trees and the same words.
- **Its tests** make branches in a scratch repository, run the hook on a request, and merge
  the trees it gives as temper merges them: a branch's edit to a section the other side
  moved lands in its new place, from either side, and a map that doesn't apply leaves the
  merge as git makes it.
