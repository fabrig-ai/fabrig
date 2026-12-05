# A copy's ways

Provisional, 2026-12-05, from `../../draft/describe-a-way.md`, sections
5 and 8. A **copy's ways** are the ways a chat's copy (`README.md`, 2)
holds in its `.temper/` at its head, judged as the check before landing
would judge them and drawn as How work runs draws an offered way, for
the view addresses `way NAME tN` and `way NAME`
(`../../client/pages/chat/conversation.md`, 3). This document is the
read of the copy's tree, the one judgement it shares with the batch and
the check, and the view's answer; the chat page's drawing is the
conversation's, and a run's own read of its copy, `read_ways`' `copy`,
takes the same judgement and the same kept trees
(`../agent/tools-ways.md`, 3).

## 1. In one page

- **The tree** (2): the copy's `.temper/` read whole at its head, pinned
  to that commit, kept by commit in the forge's working set, never
  stored.
- **Judged once** (3): composed with the stock's files the copy's
  `offer` takes and lacks, as a batch is, and laid on the home's last
  good revision, by the one judgement of
  `../../protocol/temper-dir.md`, 8.
- **The view** (4): `way NAME tN`, the way as chat N's copy holds it,
  and `way NAME`, as the project runs it now, each answered with the
  `View`'s `way` variant or `not_drawn`.
- **Who reads it** (5): as any view, and for `tN` whoever may read chat
  N, as a copy's changes are read (`changes.md`, 6).
- **Nothing stored, no wire moving** (6).

## 2. The tree

- **Its commit:** the copy's head as its record keeps it when the read
  begins (`changes.md`, 2, `to`), in the copy's repository, the
  project's home (`README.md`, 2).
- **Read whole** as a landing tip's tree is
  (`../forge/temper-dir.md`, 2): `.temper/`'s listing, its directories
  and its files, and where it holds `ci.toml` what that file's checks
  read, within the judgement's bounds (`../../protocol/temper-dir.md`,
  8). Every forge read is pinned to the commit; an answer for another
  commit or path is no read.
- **Kept by commit** in the forge's working set, never stored, as the
  check before landing keeps its trees (`../forge/temper-dir.md`, 4): a
  view at a commit kept makes no forge read. Kept by repository and
  commit, so copies at one commit share a tree; at most 8 trees, the
  least recently read going when a ninth is kept. A restart keeps none.
- **One read per commit at a time:** a view asked at a commit whose read
  is in flight waits for it, and takes its tree or its failure.
- **A read that fails** keeps nothing, and the next view reads again. A
  forge read refused busy (`Error::Busy`) ends the view's read busy, as
  a copy's changes end (`changes.md`, 6); any other failure is not
  drawn, ``chat N's copy couldn't be read at COMMIT: ERROR``, COMMIT at
  12 hexadecimal digits and ERROR the forge's error as a copy's changes
  name it.

## 3. Judged once

- **Composed as a batch is** (`../forge/temper-dir.md`, 4.1, *The
  stock's files where it takes a stock way*): for each name of the
  copy's `ways.toml` `offer` whose way's file the tree lacks, the
  gallery's built way of that name, its way's file and its own charter
  files; then, for each charter a way of the composed tree names whose
  file it lacks, the deployment's charter of that name as `temper ctl
  charter copy` writes it; each at a path the tree lacks. One
  composition serves both: the batch's tree is its files laid over the
  last good tree, the copy's is its own tree whole, so a file the copy
  removed stays removed. A tree whose `ways.toml` doesn't read composes
  nothing.
- **Laid on the home's last good revision** (`../forge/temper-dir.md`,
  3), against the deployment's charters as the root last gave them, as
  the check judges a tree that will land laid on the tree below
  (`../forge/temper-dir.md`, 4, *Laid on the tree below*): a way's line
  past 160 bytes faults only in a file the copy wrote. Everything the
  check judges is judged: hooks' `config.toml`, `ci.toml` and its
  forge's checks, the home.
- **Refused whole,** before any read of the copy's tree, where the
  project has no home or the home's tree is unread, in `WaysBatch`'s
  words (`../forge/temper-dir.md`, 4.1, *Refused whole*).
- **What it gives,** to the view and to a run's read of its copy: the
  commit judged; each name of the composed `offer`, in order, drawn as
  a batch draws one (`../forge/temper-dir.md`, 4.1, *Drawn way by way*),
  its path derived as an offered way's is
  (`../forge/change/branch-path.md`, 2.1, *A way offered*) where its own
  file has no fault and the composed `ways.toml` reads, its faults
  otherwise; the tree's other faults, the judgement's 16 at most in all
  with the count past them, each ``FILE:LINE: why``; the exits the copy
  leaves; and the paths of the files composed from the stock, which the
  copy must hold before it lands. A tree holding no `ways.toml` offers
  the stock's ways, drawn as the `ways` read draws them for a home
  holding none (`../ways/README.md`, 2).
- **At each read:** a kept tree is judged again at each view, against
  the last good revision and the deployment's charters as they stand
  then, so a landing or a settings change between two views shows at
  the next.

## 4. The view

- **The addresses:** `way NAME`, NAME one word; `way NAME tN`, N a
  task's number from 1. A name no way can have is a way the copy or the
  project doesn't offer. Any other line starting `way` is an address the
  engine doesn't serve, answered as any such
  (`../../client/pages/chat/conversation.md`, 3).
- **`way NAME tN`, drawn:** the `View`'s `way`, a `WayView`
  (`../../client/forge/records.md`, 13): `name`, NAME; `line`, the way's
  file's `line` as every reader reads it (`../../protocol/way-file.md`,
  2), empty where it has none; `path`, its row's (3); and `current`,
  whether that path equals the one `way NAME` draws for the same reader,
  false where the project offers no NAME.
- **`way NAME tN`, not drawn,** after 5's refusals, the first that holds,
  its words one line within 512 bytes:
  - the copy's `ways.toml` doesn't read: its faults, as below;
  - its `offer` doesn't name NAME: ``chat N's copy offers no way NAME;
    its ways: A, B``, its offered names in order, as many as fit whole;
  - the way's own file faults: its faults, ``FILE:LINE: why``, joined by
    `; `, as many as fit whole, then ``; and K more`` for those left
    out; where the judgement named none of them, being past its 16,
    ``FILE: faults past the 16 the judgement names``;
  - its start lands nothing (`../forge/change/branch-path.md`, 2.1):
    ``way NAME lands nothing; it has no path``.
- **`way NAME`:** the project's offered way NAME as it runs now: the
  `ways` read's `offered` row of that name (`../../client/forge/records.md`,
  13), from the home's last good revision, or the stock's where the home
  holds no `ways.toml`. Drawn as above, `current` true. Not drawn: the
  home's tree unread, ``.temper/: the home's tree isn't read yet``; no
  row of that name, ``PROJECT offers no way NAME``, PROJECT the
  project's name; a row with no path, as above. No forge read is made.

## 5. Who reads it, and refusals

In this order, the first that holds answering:

1. **As any view,** in the project's scope by a party with a role there
   (`../../client/forge/records.md`, 13); anyone else is refused as a
   view is.
2. **For `tN`, a reader who may not read chat N,** or a chat of another
   project than the view's, is refused as `task show` refuses, as a
   copy's changes are (`changes.md`, 6), with no forge read made.
3. **An ended task:** not drawn, ``chat N is closed; How work runs shows
   what landed``. Its copy was deleted as it closed (`README.md`, 2),
   and the landed way drawn in its place would show a way the chat may
   never have written (`../../draft/describe-a-way.md`, 10). The engine
   keeps no mark that an ended task was a chat, so any ended task is
   answered so.
4. **A live task holding no copy:** not drawn, ``task N holds no copy``.
5. **No home, or the home unread:** not drawn, in 3's words.
6. **The tree's read** (2), then the judgement (3) and 4's answers.

## 6. Upgrades

- **Nothing stored:** the kept trees live in memory alone.
- **No wire moves:** the `View`'s `way` variant, declared and sent by
  nothing since the stock ways retired
  (`../../protocol/configuration/settings.md`, 8), carries the answer
  again, and addresses are text. A client from before draws the variant
  as nothing until it reloads; an engine from before answers both
  addresses as addresses it doesn't serve, and the chat says the view
  couldn't be drawn.
- **dev.fabrig.ai** needs no step.

## 7. Testing

Focused, in the crates' own tests and the engine's domain world over
the fake forge:

- **One judgement:** a table of trees, a good one, one with a fault of
  each kind a way's or a charter's file can hold, a line past 160 bytes
  in a file the copy wrote and in one it kept, and a copy taking a
  stock way without its files, each judged as a copy's, by `WaysBatch`
  given the same offer and files over the same last good tree, and by
  the check before landing given the composed tree whole: the same
  faults and paths from each.
- **The view,** rows of the engine's domain world: a copy whose head
  adds a way, drawn, `current` false; one whose way's file faults, not
  drawn naming the fault and its line; one taking a stock way without
  its files, drawn; a name the copy doesn't offer, naming its ways; a
  reader who may not read the chat, refused with no forge read; a closed
  chat; a live task holding no copy; `way NAME` as the project runs it,
  `current` true, and a copy leaving it unchanged drawn `current` true;
  a second view at the same head making no forge read, and one after a
  save reading the new head; a forge read refused busy ending busy.
- **The keep:** two views at one commit in flight making one read; a
  ninth tree kept letting the least recently read go.
- **The addresses:** each form, and a line of three words or a bad `tN`
  answered as an address not served.

## 8. Later

- **A change's branch** judged as a copy is, once a goal's work asks for
  it (`../../draft/describe-a-way.md`, 10).
- **The judgement kept** with its tree, where judging at each view
  costs.
