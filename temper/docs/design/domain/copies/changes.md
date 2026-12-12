# A copy's changes

Provisional, 2026-12-02, for the pane of `../../draft/one-door.md`, 8.1,
which holds the copy's files and its diff. A **copy's changes** are what
its chat changed in its copy (`README.md`, 2): each file changed between
two of the copy's commits, with its lines added and removed, and their
unified diff, whole or for one file, read on the client's wire under the
chat's visibility. This document is the read; the terminal's pane draws
it (`../../client/tui/pages/copy.md`, 10).

## 1. In one page

- **Two spans** (2): `base`, from the copy's base to its head, all its
  chat changed; and `turn`, from the head recorded at the start of its
  latest turn to its head now.
- **The files** (3), found by comparing the two commits' trees: each
  added, removed, modified or renamed, with its lines added and removed,
  or named binary, or cut where a side is too long to read whole.
- **The diff** (4): the files' unified diff in git's form, by skein's
  line diff, whole or for one file.
- **Bounded** (5): at most 64 files and 256 tree pages read, 262,144
  bytes read of each side, 262,144 bytes of diff, each with a cut naming
  where it stops. A finished walk is kept for its commits, so a diff
  asked after the counts reads no tree.
- **Who reads it** (6): whoever may read the chat; anyone else is
  refused as `task show` refuses, with no forge read made.
- **On the client's wire** (7), a read of its own. The copy's record
  keeps one defaulted member for the turn's start, and no version moves
  (8).

## 2. Its two commits

- **`to`** is the copy's head as its record keeps it when the read
  begins (`README.md`, 2, *Its record*): where its settled saves and
  deliveries left it.
- **`from`** is, for `base`, the copy's base as its record keeps it: the
  landing branch's tip the copy was made at, or the one a replay moved it
  onto (`offers.md`, 6). For `turn`, it is `turn_from` in the copy's
  record: the copy's head as each new attempt is assigned, even if a
  turn parked without a save or replay report clearing the previous
  assignment. A settled write or an answer leaves `turn_from` alone:
  while a turn runs, the read holds its changes so far, and once it
  parks, all it changed.
- **Pinned:** every forge read is pinned to the two commits, so a copy
  that moves while the read runs changes nothing it answers. The answer
  names both, for a client to match against the copy it draws.
- **Two trees, not a history:** the change is between the two commits'
  trees, whatever commits lie between them. A turn that replayed the copy
  onto a newer landing (`offers.md`, 6) holds what the replay brought
  too.

## 3. The files

- **Found by comparing trees:** the two commits' root trees are read by
  skein's `Tree` (skein's `forge/vocabulary.md`, 1.2), and each pair of
  entries of one name compared by object id and mode. Equal, the entry is
  unchanged and a tree is not entered; two trees that differ are entered
  and compared alike; an entry on one side alone is added or removed, a
  tree with every blob beneath it. A blob that became a tree, or a tree
  that became a blob, is the one side's blob and the other's blobs, each
  added or removed. The walk goes in path order: whole paths compared
  bytewise, a tree's name sorting as if a `/` followed it, as git orders
  a tree's entries. It stops at its 129th changed path, twice the files'
  bound and one more, so that renames pair within what it reached, or at
  its bound on reads (5).
- **Each file's change:** `added`; `removed`; `modified`, its blob or its
  mode changed; or `renamed`, a removed blob and an added blob of one
  object id, each paired with the first such other in path order, listed
  once at its new path with its former one. A rename is an exact one: a
  file renamed and edited in the span is listed removed and added.
- **Its lines:** `counted`, the lines added and removed by skein's line
  diff (skein's `runtime/lib-bytes.md`, 1.4, `diff::counts`), from each
  side the file has, read at its commit by its path (`File`); `binary`,
  where either side holds a zero byte in its first 8,000 bytes, as git
  judges a file binary, or the entry is a submodule, whose text is no
  file's; or `cut`, where a side is longer than 5 lets the read take
  whole and neither is binary. A rename, and a file whose mode alone
  changed, read no side and count none. A symbolic link counts as the text of its target, as git
  diffs it.
- **In path order,** a rename at its new path.

## 4. The diff

- **Asked for,** the read adds the unified diff of the files it lists
  whose lines are counted and whose text changed, in the list's order,
  each by skein's `diff::unified` under its path
  (`runtime/lib-bytes.md`, 1.4). A binary file, a cut one, a rename and a
  mode's change write no text: the list names each.
- **One file:** asked with a path, the read answers the whole list's
  file whose path, or whose former path where it was renamed, is that
  path, and the diff is that file's alone. Its forge reads are the
  walk's and that file's sides. A path no listed file has answers no
  file and is not refused. The path asked is matched against the walk's
  paths: no forge read is made by it.

## 5. Bounds and the cut

- **Files:** at most 64 listed. `cut` names where the list stops, so
  that every changed file whose path sorts before it is listed and none
  after: the first file past the 64, or the path the walk stopped at
  before reading it. None when every changed file is listed. A path
  asked alone (4) answers only a file the whole list holds, and that
  list's `cut`, so a file past the list isn't read alone.
- **The walk's reads:** at most 256 tree pages, past which the walk
  stops where it would read next. The engine's forge client takes 8
  entries a page (`forge.client.rows`), so a change deep in wide
  directories costs a read per 8 of their entries on each side.
- **Sides:** each read whole up to 262,144 bytes, and within one forge
  answer (skein's `forge/client.md`, 2.2); a longer side makes the file's
  lines `cut`, and the file is still listed.
- **The diff:** at most 262,144 bytes. Where a file's text doesn't fit
  whole, it is cut at a whole line (`runtime/lib-bytes.md`, 1.4), the
  diff stops there and `diff_cut` names that file: the files after it
  write no text. None when the diff holds every listed file's text.
- **Forge reads:** the walk's, one per page of a tree that differs, and
  at most two per listed file, made one at a time. The read answers once
  they are in, as the documents' reads do (`../documents/README.md`, 8).
  A side is never kept: each read reads its files' sides again. A walk
  is kept (below).
- **A read keeps its place:** a read under way passes the place its
  answered call held to its next forge read, asked once that place is
  reclaimed and before the engine's read line
  (`../forge/keeping-up.md`, 3, *A freed call goes to the line first*)
  or the forge client's keeping reads (skein's `forge/client.md`, 5,
  *Refused at the entrance*) can take it. So neither its own finished
  call, nor a keeping read queued meanwhile, nor a line formed meanwhile
  leaves it busy partway. The user's report
  of 2026-12-12: every read of one chat's changes was held 6 to 29
  seconds, then ended busy, ask after ask. Each step had asked its next
  forge read in the decision that answered its last, while the finished
  call's place still counted, so a walk held two of the forge client's
  four places (`forge.client.pending`) at each step. The keeping reads,
  queued whenever a place is free, took the others, and a walk of tens of
  reads met a full client partway. It ended busy, keeping nothing (*A
  walk kept*), and the client's next ask walked again from its first
  page: held for its walk so far, its reads paced by the client's two
  calls in flight (`forge.client.calls`) and its window, then busy. The
  busy was the engine's own forge client's, not the forge's or its
  connector's: a connector's busy reaches the client as an invalid
  answer, never as busy (skein's `forge/client.md`, 2.3).
- **A walk kept:** the engine keeps the 16 walks it finished or used
  last, each by the repository it read and its two commits, `from` and
  `to`: the changed paths it found with their objects, and where it
  stopped. A read whose repository and commits name a kept walk reads
  no tree, only its listed files' sides, whether it asks the diff, the
  counts or one path. Commits name their trees, so a kept walk is never
  stale. A walk a failed or busy forge read ended is not kept, and an
  engine that starts keeps none. So the pane's diff, asked at Ctrl-o
  after its counts were read at the same commits
  (`../../client/tui/pages/copy.md`, 10, *Its reads*), costs its
  files' sides alone. The user's finding of 2026-12-06: that diff, two
  files in `temper/docs/design/draft/`, took 7.2 s, each span's read
  walking again, about 90 forge reads one at a time, 70 of them pages
  of that directory's 278 entries, eight a page (`forge.client.rows`),
  each page reading its tree again on GitHub (skein's
  `forge/github-operations.md`, 1.5).

## 6. Who reads it, and refusals

In this order, the first that holds answering:

1. **A reader who may not read the chat** is refused as `documents show`
   refuses one (`../documents/README.md`, 8): as `task show` would, with
   no forge read made.
2. **A task with no live copy,** one that never held a copy or whose
   chat has ended: `task T holds no copy`.
3. **A last turn not known** (2): a `turn` read of a record without a
   start, including a record from before this member was kept, is
   refused until its next turn: `task T's last turn is not known yet`.
4. **A busy forge at its start:** before its first forge read, a read
   that finds the engine's reads in flight at their bound, the forge
   client with no place for it (`has_room`), or its request budget
   holding every class (`is_held`; skein's `forge/client.md`, 6) ends
   busy then (jig's `Why::Busy`), with no forge read, rather than wait
   for the forge and hold the client's exchange meanwhile. Under way, it
   waits for the budget as any fresh read does, since ending it would
   lose its walk so far (5, *A read keeps its place*).
5. **A forge read that fails:** refused naming the forge's error, as the
   documents' reads name it; but a forge read refused busy
   (`Error::Busy`: the forge client's admission full, its read line
   waiting, or the engine's own reads in flight at their bound) ends the
   read busy (jig's `Why::Busy`), as a read the engine can't admit ends,
   never a refusal: it is transient, a client asks it again
   (`../../client/tui/pages/copy.md`, 10, *Which answer stands*), and a
   refusal's words are for what lasts (the user's report of 2026-12-05,
   the terminal's pane drawing "connector admission busy").

A span with no change answers no file and an empty diff, and a path that
no file changed answers no file: neither is refused.

## 7. On the client's wire

A read of its own on the client's wire, its version frozen, so a client
of another layout is refused at the hello (`../../protocol/wires.md`,
9). Its names are `client-wire-v1.schema`'s:

- **`Read`'s `copy_changes`,** a `CopyChangesRead`: the chat's `task`;
  `since`, a `CopySince`, `base` or `turn` (2); `path`, none for every
  file (4); and `diff`, whether the diff is added.
- **`CopyChangesAnswer`,** its `result` a `CopyChangesShown`: `changes`, a
  `CopyChanges`, or `refused`, a `CopyChangesRefusal` holding its
  `words` (6).
- **`CopyChanges`:** `from` and `to` (2); `files`, each a
  `CopyChangedFile` of its `path`, its `change`, a `CopyFileChange`
  (`added`, `removed`, `modified`, or `renamed`, a `CopyRenamed` holding
  its former path, `from`), and its `lines`, a `CopyLines` (`counted`, a
  `CopyLineCounts` of lines `added` and `removed`, or `binary`, or `cut`);
  `cut`, where the list stops; `diff`, the unified text, empty unless
  asked; and `diff_cut`, the file the diff stops at (5).

## 8. Upgrades

- **One stored member and no version moving:** the copy's record gains
  `turn_from`, the head its latest turn started from, defaulted to none.
  An older record reads with no start until its next turn (6). The read
  and its answer stay on the client's frozen wire (7).
- **skein's line diff** diffs a long text changed in one place closely
  (`runtime/lib-bytes.md`, 1.4), so a work's documents' saves and
  `documents change` show such a change so too. Nothing reads back the
  text it wrote.

## 9. Testing

Focused, in the crates' own tests:

- **The files** from base to head: added, removed, modified and a mode's
  change, with their lines, in path order.
- **The diff,** whole, and for one file by its path and by a rename's
  former path.
- **The last turn:** assignment records the head, saves and answers
  leave it alone, and the next assignment replaces it even if the
  previous assignment was not cleared. The read pins its trees at
  that start and the current head; it is refused while the start is not
  known.
- **The record:** the binary's layout round trips the turn's start;
  a layout from before this member was kept reads without one.
- **Bounds:** 65 files listing 64 with `cut` naming the 65th; a walk
  past its pages stopping with `cut` where it stopped; a side past its
  bound counted `cut`; a diff past its bound stopping at a whole line,
  `diff_cut` naming its file and the files after it writing none.
- **A walk kept:** a read of the same repository and commits as a
  finished one, asking the diff where the first asked counts alone,
  makes no tree read, only its files' sides, and answers its files as
  the first did, with the diff; a 17th pair drops the one used longest
  ago, whose next read walks again; a walk ended by a failed forge read
  is not kept.
- **Named as such:** a binary file and a submodule `binary`; a rename
  with its former path, counting none; a file renamed and edited listed
  removed and added.
- **Who reads it:** a reader who may not read the chat refused with no
  forge read made; a task with no copy; a forge read's error named; a
  forge read refused busy, during the walk or at its first read, ending
  the read busy with no words; a read asked while the forge client's
  budget holds ending busy at once, with no forge read.
- **A read keeps its place:** a walk under way, every other place of the
  forge client held by keeping reads, reads to its end and answers its
  files, never busy partway.
- **skein's line diff:** counts agreeing with `unified`'s lines; a long
  text with one change diffed as a short one.
- **The wire:** the read and its answer round trip.

## 10. Later

- **The browser's pane** draws it once the web's chat in a copy does
  (`../../draft/one-door.execution.md`, C6).
- **A `temper ctl` command** printing it, once a person or an agent
  needs it outside the pane.
- **Renames by likeness,** as git finds a file renamed and edited, once
  reading every removed and added file's sides pays for it.
- **Reads together:** several forge reads in flight at once, where one
  at a time makes a large change slow; and two reads of one pair asked
  together sharing one walk, where each now walks.
- **Wider tree pages:** a tree read by pages bounded by the answer's
  bytes rather than `forge.client.rows`, so that a first walk through
  a wide directory costs a read or a few rather than one per eight
  entries on each side: the first walk of the finding in 5, *A walk
  kept*, is still about 90 reads, a run's end reading the counts.
  Skein's, for every reader of trees: its forge client bounds every
  list but `Branches`' by `rows` (skein's `forge/client.md`, 2.3).
- **A walk kept partway:** a walk a busy or failed forge read ended
  under way kept where it stopped, so the next ask of its pair reads on
  from there rather than from its first page. Until then a walk under
  way ends busy only for what 6, 5 names, and a rate refusal the forge
  gives under way holds it until the forge's reset.
