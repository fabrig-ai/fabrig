# A goal's own plan

Provisional, 2026-11-28, from `../../draft/any-project.md`, section 5
(`../../draft/any-project.execution.md`, section 1, A2). How a goal
holds a plan of its own in `.goal/` on its branch: whose `.goal/` is,
how the goal's design delivery bounds it, the prepared landing head
that leaves it out of what lands, the part of the check before landing
that binds to that head, the close, and the record that keeps it once
the goal lands. The stock's `design` file tells a goal to use it, by the
path its brief names (2; `../../draft/any-project.md`, 4.2).

## 1. In one page

- **`.goal/`** is a directory at the root of a goal's own branch g
  (`branches.md`, 1): the goal's where g's base held none as g was
  made, and the project's, ordinary content, where it held one (2). A
  change into the base, a Pair offer or any other direct landing has no
  `.goal/` of a goal's: one there is ordinary content.
- **Delivered** by the goal's own design delivery, as regular Markdown
  files at its top level, within bounds (3).
- **Never landed:** a goal's landing whose branch holds the goal's
  `.goal/` lands a prepared head, the goal's tip with `.goal/` as the
  base holds it, made by a job on a branch of the landing's own; g
  keeps its plan, and every write the landing makes goes to g (4).
- **Checked:** the check before landing gains a second part, `.goal/`'s,
  beside `.temper/`'s: nothing of a goal's `.goal/` lands, and a base
  that gains `.goal/` holds the landing (5).
- **At the close:** the closer lands by a prepared head where `.goal/`
  is at stake, as before where it isn't, and lands nothing where the
  goal's only diff is its plan (6).
- **Kept** on the goal's record once its landing lands, bounded, the
  landing's pull request naming the files and never their text (7).

## 2. Whose `.goal/` is

- **Recorded at g's making:** the making (`branches.md`, 1, *Held by its
  goal*) reads, pinned to the commit it makes g at, whether that
  commit's root holds an entry named `.goal`, of any kind, before it
  writes. The hold of g keeps the answer, `DotGoal`:
  - `goal`: the base held none, so `.goal/` on g is the goal's;
  - `project`: it held one, so the path is the project's, and the goal
    holds no `.goal/`;
  - `unrecorded`: a hold made before this build; read as no `.goal/` of
    the goal's, so such a goal lands as before.
- **One read of the making's:** the probe is made after the landing
  branch's tip is read and before the write's entry is committed, and
  its answer is saved with that entry, in the same decision. A probe
  that fails, or answers for another commit, is no answer: the making
  waits and reads again as its other reads wait (`branches.md`, 1), and
  never takes a failure for absence. A making that reads the tip
  afresh (a restart cut before its entry, a full outbox's wait, a
  release after a making that failed) probes the commit it then makes g
  at. A g found already there keeps what its hold holds.
- **Never changed:** the record holds for the goal's life. A base that
  gains `.goal/` later changes nothing of it (5).
- **Said in its brief:** a design writer's Home line (`branches.md`, 3,
  *Its brief says so*) is followed by a second that names the goal's
  plan, or says the goal holds none, so that the charter's words name
  the plan by the path the brief gives and never `.goal/` itself
  (`../../draft/one-door.execution.md`, 2):
  - `goal`: `The goal's plan is .goal/ on the goal branch: Markdown
    files at its top level, delivered as design, left out of what lands
    and kept on the goal's record.`
  - `project`: `This goal holds no plan of its own: its base held .goal/
    as the goal began, so .goal/ is the project's, ordinary content.`
  - `unrecorded`: no second line. Such a goal lands as before (4), so
    its brief names no plan, and the charter's words keep its plan in
    its specs and its report note.

  The words that read these lines are the stock's `design` file
  (`../../draft/any-project.md`, 4.2): "the path your brief names for
  the goal's plan", and "where your brief names no plan of the goal's
  own". The line's words are the brief's alone; a later path for the
  plan (one door's documents) changes the `goal` line and no charter.

## 3. Delivered

- **By the goal's own delivery** (`branches.md`, 3;
  `../worker/checkouts-push.md`, 2), which takes Markdown alone,
  anywhere, as before. Where a design delivery adds or modifies a path
  under `.goal/`, the tree it pushes holds under `.goal/`:
  - regular files alone, at its top level: no link, no submodule, no
    directory;
  - each named with at most 128 bytes, ending `.md`, holding at most
    65,536 bytes;
  - at most 32 files, and at most 262,144 bytes in all.
- **Refused** otherwise, before the push and after the tip's merge, as a
  path that isn't Markdown is: the refusal names the first path in
  git's order and why, `a goal's .goal/ holds regular Markdown files at
  its top level, within bounds: PATH: WHY`, WHY one of `a link`, `a
  submodule`, `in a directory`, `a name past 128 bytes`, `past 65,536
  bytes`, `past 32 files` or `past 262,144 bytes in all`. A delivery
  that only deletes under `.goal/`, or touches nothing there, meets none
  of them; what a change put there is the change's.
- **Whoever's `.goal/` it is:** the worker isn't told whose it is, so the
  bounds hold for a goal's design delivery to a project's `.goal/` too,
  and never for a change's. A field telling it, set for every goal that
  holds its own, would leave those goals' runs to no worker of the
  build before (`../../protocol/wires.md`, 8).
- **Read where design is read:** each change starts from g's tip or its
  dependencies' checked work, so its checkout holds `.goal/`, and a
  spec cites it by path and heading. A lasting document never cites it.

## 4. The prepared landing head

A goal's landing into its base (`change/README.md`, 1, *A change on its
requester's held branch*) lands g whole. Where g holds the goal's
`.goal/`, a prepared landing lands it instead:

- **A prepared landing** is a change into the base whose *source* is a
  goal's own branch, its bytes parameter 21, the branch's name. Its own
  branch, `temper/<root>/c<task>` (`branches.md`), held by it from its
  batch and written by its producer alone, holds its prepared heads,
  and its pull request is that branch's into its landing branch. It is
  otherwise a change on its requester's held branch: no producing
  agent, its words its requester's, one at a time on its source, which
  its goal holds and it never deletes. Parameter 21 beside number
  parameter 11, or beside parameter 16, 17, 18 or 19, refuses the start
  as a malformed parameter.
- **Its head** is prepared from the source's tip S and the base's tip B:
  a commit whose tree is S's with the root's `.goal` entry as B's root
  holds it, none where B holds none, its parents its branch's tip and
  S, or S alone where the branch's tip is S, a commit even where S's
  tree is already that tree. Its producer, job kind 5
  (`../worker/jobs.md`), makes it and pushes it as a fast-forward onto
  the change's own branch, which the change makes at S as it starts.
  The change keeps on its row the source tip and the base tip its last
  preparation was asked for, `source_head` and `prepared_base`, saved
  in the decision that makes the job. Once the job has ended it reads
  its branch, and takes a tip whose parents are the head before and S,
  or S alone, as the head prepared from them, and the head before
  itself, unmoved, where the job delivered nothing; a tip of any other
  form, S itself among them, is drift (`change/drift.md`, 1).
- **No pull request before its first head:** it opens its pull request
  once its branch holds a prepared head, so no CI, review or person
  sees the source's `.goal/`.
- **A source that moves** is taken as any move of a held branch is
  (`change/drift.md`, 1): a move temper's writes explain is the source's
  new tip, and any other holds as drift. Where the comparison of the
  source tip it last took and the new one (`Read::Compare`) is whole and
  names paths under `.goal/` alone, the change takes the new tip as its
  `source_head` with no new head, since nothing that lands differs. Any
  other move prepares its head again, and the change steps at no head
  until that head is prepared; a head prepared again is checked again,
  as any new head is.
- **A base that moves** prepares it again where the base's tip holds
  `.goal` (5), and where a rule or the check makes it up to date
  (below); otherwise its head stands.
- **Its writes go to its source:** its repairs and resolutions start at
  the source's tip, a resolution's with the base merged in, and push to
  the source, taking its writer slot under the goal's hold, as a change
  on a held branch does (`change/README.md`, 1); each such push is a
  move of the source, prepared again. Under the queue, its update is the
  merge job's merge of the base into its source (`../worker/jobs.md`,
  kind 3), never the forge's update of its pull request, since its own
  branch holds prepared heads alone; the merged source is prepared
  again, so its head contains the base's tip once its source does.
  Under the turn its head is a member's head as any other
  (`../landing.md`, section 3), and a resolution there is its source's.
- **Landed** as any change: its head, merged or squashed, contained by
  its landing branch. What it landed of its source is its `source_head`.
- **Closing:** landed, cancelled or failed, it deletes its own branch, as
  any change does (`branches.md`), and leaves its source to the goal.
  For the goal's release (`branches.md`, *Deleted as their tasks
  close*), the goal's branch has landed where a landed change whose
  source it is has its last known tip as `source_head`.
- **Why a head of its own, written by code:** a commit on g taking the
  plan out broke the catch-ups, repairs and reopened closes that follow
  it (`../../draft/any-project.notes.md`, section 1), and a pull request
  from g lands what g holds. The prepared head is a projection of g's
  tip, made by code: every write stays on g, and the head follows g.
  Its tree is set, not merged, so preparing it meets no conflict, and
  since nothing but its job writes its branch, each head is the
  projection of a source tip. Turned down: preparing by merging g into
  the landing's own branch, which kept the landing's repairs off g and
  lost them with a landing that ended; and the forge's update of the
  prepared branch, whose merge a later projection would drop.

## 5. The check

The check before landing (`temper-dir.md`, 4) has two parts, `.temper/`'s
and `.goal/`'s. `.temper/`'s landed first, so `.goal/`'s adds to it
(`../../draft/any-project.md`, 5.1, *One check with `.temper/`'s*): the
probe reads, pinned, what each part needs of a commit's root, and one
listing of it may serve both; one pass names the head, the base's tip
and the commit judged for both; and the step that decides a merge or
admits a change to a turn asks both.

- **What it covers:** a change into a landing branch (`temper-dir.md`,
  4) that lands a goal's own branch whose hold says `goal` (2): one whose
  source it is (4), or a change on it as its requester's held branch
  (`change/README.md`, 1). No other change: a direct change holding
  `.goal/`, and a goal's landing whose hold says `project` or
  `unrecorded`, land as before, `.goal/` ordinary content.
- **The probe:** whether the change's head, and the base's tip, hold an
  entry named `.goal` at their root, pinned to those commits and kept in
  memory by head and base, as `.temper/`'s probe is. A probe that fails
  waits and is read again at the next step; it never refuses or
  repairs, and is never taken as absence.
- **The tree that will land:** under the queue, the change's head; under
  the turn, its own head, judged before it joins (*Under the turn*,
  below).
- **Judged:**
  - *A landing on the goal's held branch* passes where neither its head
    nor the base's tip holds `.goal`. Otherwise it ends with no change,
    its words `the goal's branch at COMMIT holds .goal/, which a landing
    of the branch itself would land: its landing is made again, by a
    prepared head.`, COMMIT the head or the base's tip that holds it, 12
    hex digits, for its requester to make it again (6). No repair is
    due: a repair would take the plan off g.
  - *A prepared landing, its base holding no `.goal`,* passes where its
    head holds none. Otherwise, a head prepared against a base that held
    one, its head is prepared again against the base's tip (4).
  - *A prepared landing, its base holding `.goal`:* the base gained it,
    since the goal's hold says `goal`. The change holds, `GoalBase`, its
    words `the base's tip at COMMIT holds .goal/, which goal G's branch
    did not start from: the goal's plan stays on its branch, and its
    landing keeps the base's .goal/. Release it to land so.`, COMMIT 12
    hex digits; it escalates as any of the change's holds does. Its
    release is kept on the change's row, `goal_base_released`, so no
    restart or later base tip holds it again. Released, it passes where
    its head was prepared against the base's tip judged
    (`prepared_base`); otherwise its head is prepared again against that
    tip, so the base's `.goal/` is kept.

  No repair is due for a prepared landing: code made its head.
- **Under the turn:** a member is judged at its own head before it
  joins, as `.temper/`'s part judges a member's head first. A prepared
  head holds `.goal` only as its base did, so its prefix leaves `.goal/`
  as the prefix below holds it, and the candidate is judged by
  `.temper/`'s part alone. A base that gains `.goal/` after a member
  joined lands keeping the base's entry, the merge's, with no hold.
- **Temper's own,** as `.temper/`'s part is: no landing rule or setting
  removes it.
- **After a restart** the head is judged again, the pass being kept in
  memory alone; a release of `GoalBase` stays on the row.

## 6. At the close

- **The land step** (`branches-closer.md`, 1, step 2), for a goal whose
  hold says `goal`, reads pinned listings of `.goal` at the goal's
  branch's tip and at the base's tip before it makes its change. Where
  either holds `.goal`, its change is a prepared landing (4); where
  neither does, a landing on the held branch as before, so a goal that
  never wrote a plan lands as it did. A read that fails waits and is
  read again, as an unknown containment is (`branches-closer.md`, 1,
  *Whether the base holds the goal's tip*). A read the client refuses
  `Busy` at its admission waits in the forge's read line instead
  (`keeping-up.md`, 3, *Reads waiting for room take turns*), and an
  answer already read at those pinned commits is kept while it waits:
  begun again from the tips at each refusal, it lost its turn to every
  other caller's read while the client was full, and its goal never
  closed.
- **Its words** are the land step's, and a prepared landing's then end
  with a blank line and a line naming the plan, never its text: `Goal G's
  plan stays on its record in temper and lands nothing: .goal/A.md,
  .goal/B.md.`, the regular files the branch's listing names whose names
  end `.md`, in name order, at most 32, then `, and N more` where the
  listing names others; no line where it names none. So the landing's
  pull request names the goal and the plan's files.
- **Made again, prepared:** a landing on the held branch that ends with
  no change for `.goal/` (5) is made again, as any that ends without
  landing (`branches-closer.md`, 1, *A landing that ended is never the
  end*), and its listing then finds `.goal`.
- **`"branch": "mine"`:** a goal's own landing asked through `change`
  (`change/README.md`, 1) is a prepared landing where the goal's hold
  says `goal`, whatever its branch holds; its words are the goal's.
- **What lands, leaving out `.goal/`:** for a goal whose hold says
  `goal`, where the base doesn't hold the goal's tip, the closer reads
  the comparison of the base's tip and the goal's tip (`Read::Compare`)
  before it makes the land step; a goal whose hold says `project` or
  `unrecorded` reads none, its `.goal/` landing as content. Where it
  is whole and names paths under `.goal/` alone, nothing of the goal
  lands: the land step is skipped, its plan is kept from the goal's tip
  (7), and the report's landing part reads `The landing: none, the
  goal's branch held only its plan.` Otherwise the land step is made.
  The same holds after a landing whose result is in while the goal's
  branch has moved past what it landed: a move under `.goal/` alone
  makes no land step.
- **Containment by source:** where the closer reads whether the base
  holds the goal's tip (`branches-closer.md`, 1), a landed prepared
  landing whose `source_head` is that tip stands for it, as a landed
  change's head does today, its merge commit standing in the ancestry
  read for a squash.

## 7. Kept on the goal's record

- **Once its landing lands:** as a prepared landing is told it landed,
  code keeps `.goal/` from its `source_head`, the tip that landed but for
  `.goal/`, for the goal holding its source. For a goal whose only diff
  is its plan, its closer asks the same from the goal's tip, before it
  reports (6). A later keeping for the same goal replaces it.
- **The read:** `.goal/`'s listing at that commit, then each regular
  file's bytes, each answer pinned to that commit and path, within 3's
  bounds: the regular files at its top level whose names end `.md`, in
  name order, while they number at most 32 and hold at most 262,144
  bytes in all, each of at most 65,536 bytes. What it leaves (a link, a
  submodule, a directory, a file past its bound, files past the count
  or the total) it counts. A read that fails is read again after the
  forge client's backoff, doubling to its `poll_max`, as the closer's
  reads are; the landing and the report wait for none of it.
- **The record:** `GoalPlan`, a forge family keyed by the goal: `goal`;
  the repository, its forge and id; `commit`; and its state, `reading`
  while its read goes on, or `kept`, with `files`, each a name and its
  bytes, and `left`, the count it left. Saved as `reading` in the
  decision that asks it, and whole as `kept` once its read is whole, so
  a restart takes a `reading` row up again at its commit. Erased with
  the goal's record, in the decision that unnames the goal's task (jig's
  `domain/connectors.md`, 3.4), and with its repository's release
  (`../../protocol/store.md`, 2).
- **Read by** nothing of this build: the goal's page draws it in a later
  pass (10).

## 8. Upgrades

- **The store:** `Hold` gains `dot_goal`, its default `unrecorded`; the
  change's row gains `source`, `source_head`, `prepared_base` and
  `goal_base_released`, each with its default; the change's hold causes
  gain `GoalBase`, appended; `GoalPlan` is a new family
  (`../../protocol/store.md`, 2). No version moves. An older build
  refuses to open a store holding a `GoalPlan` row or a `GoalBase` hold:
  going back past this build takes the previous generation.
- **Jobs:** kind 5 is new. A worker declares it once built, and the
  engine places it on no worker of an older build
  (`../../protocol/wires.md`, 8): a prepared landing waits for one,
  saying why.
- **No wire moves:** the worker isn't told whose `.goal/` is (3).
- **Goals already running** hold `unrecorded` and land as before. A goal
  of this build whose branch never holds `.goal/` lands as before.
- **dev.fabrig.ai** needs no step by hand for the plan: fabrig's main
  holds no `.goal/`, so its goals hold `goal`. Its goals write
  `.goal/contracts.md` once the stock's `design` file asks them to,
  from the charters A3's by-hand step applies
  (`../../draft/any-project.execution.md`, section 1, A3), and their
  landings leave it out.
- **The brief's second line** (2) is the engine's: a goal's next run
  after a redeploy reads it, whatever charter revision it runs under.
  A goal holding `unrecorded` reads none.

## 9. Testing

The forge domain's focused tests over the fake forge; the closer's policy
and its stories in the engine's domain world; the checkout and worker
worlds for the delivery and job 5, a real-git story compiled; fuzzy
where it says.

- **Whose:** g made at a tip with no `.goal` holds `goal`, with one
  `project`, and the brief's second line says each, word for word (2);
  a hold `unrecorded` gives no second line; a failed probe waits; a restart
  cut before the entry probes the tip it then makes g at.
- **Delivered:** a design delivery adding `.goal/plan.md` reaches g; a
  link, a directory, a file past 65,536 bytes, a 33rd file and a plan
  past 262,144 bytes are each refused, naming the path; a delivery that
  touches nothing under `.goal/` meets no bound.
- **Job 5:** at S and B, the tree is S's without `.goal`, or with B's;
  its parents the tip and S, or S; a fast-forward; a commit where the
  tip is S, even with S's tree already that tree; nothing delivered
  where another tip already holds that tree and S.
- **A plan delivered and landed:** a goal delivers `.goal/plan.md`, a
  change lands into g, the closer closes and lands by a prepared head,
  under the queue and under the turn; the pull request names the file
  and holds none of its text; main's tree holds no `.goal`, g still
  does, the record keeps it, and g is deleted as the goal closes.
- **A catch-up, a refused close and its repair:** a close found outdated
  catches g up and the landing that follows leaves `.goal/` out; a
  refused close's repair lands into g, and so does the landing after
  it; g keeps `.goal/` throughout.
- **A moved head and base:** a source move outside `.goal/` prepares
  again; one under `.goal/` alone is taken with no new head; under the
  queue a base move updates the source by the merge job and prepares
  again; a repair pushes to the source.
- **A restart:** at each step of a prepared landing (its job made,
  delivered, its branch read, its check passed), the change takes its
  head and judges it again; a `GoalBase` release stays; a `reading`
  record is read again.
- **Only its plan:** a goal whose branch differs from main only under
  `.goal/` makes no land step, keeps its plan and reports `The landing:
  none, the goal's branch held only its plan.`
- **A base holding `.goal/` from the start:** the hold says `project`,
  the brief says so, and the landing lands g whole, `.goal/` and all.
- **A base gaining `.goal/`:** the landing holds `GoalBase`; released,
  it lands keeping main's `.goal/` and none of the goal's.
- **A direct change holding `.goal/`:** a change into main adding
  `.goal/x.md` lands it, the check not covering it.
- **Fuzzy:** design pushes, merges into g, plan-only moves, base moves
  and restarts in any order: no landing's tree holds the goal's `.goal`
  entry, and every head checked is the projection of a source tip.

## 10. Later

- **Shown:** the goal's page reading `.goal/` at g's tip while it runs,
  and from its record after (`../../draft/any-project.md`, 5.1, *Shown
  while it runs and after*).
- **The pull request's list at landing:** a prepared landing's pull
  request lists the plan as its land step found it; a later move under
  `.goal/` alone changes the record, not the body. An edit of the body
  at landing would keep them the same.
- **A merge style that rewrites commits:** a repository whose forge
  merges by rebase alone replays the source's commits, `.goal/`'s among
  them, and lands a tree no check judged. The queue's check is observed,
  not made atomic with the forge's merge, as for `.temper/`'s part
  (`temper-dir.md`, 4, *Then it may land*).
- **A goal's own landing's words:** a `"branch": "mine"` landing's words
  are the goal's, so its pull request names the plan only where the
  goal's words do.

## 11. Open questions

None.
