# A repository's `.temper/`, read and guarded

Provisional, 2026-11-28, from `../../draft/ways-temper-dir.md`, sections
1, 5 and 6 (`../../draft/ways.execution.md`, W2). How the forge reads
the home repository's `.temper/` at its landing branch's tip and keeps
it as the project's repository revision, how it checks `.temper/`
before a change lands, and the owners' sign-off. Revised 2026-11-30
from `../../draft/archive/temper-dir-settings.md`, sections 3.1, 3.4 and 6
(`../../draft/archive/temper-dir-settings.execution.md`, S1): each of a
project's writable repositories' own revision, which keeps its
`.temper/ci.toml`, and an owner's approval of every change of that
file. What is read of the files, and the judgement made of them, is
`../../protocol/temper-dir.md`.

## 1. In one page

- **The read** (2): the home repository's `.temper/` at one tip of its
  landing branch, every file at that commit or none, at adoption, at a
  move touching it, at a change of home and at an engine's start.
- **The repository revision** (3): what a read gave, judged, saved as a
  record of the project's own that only a landing moves; a read that
  fails or doesn't judge good keeps the last good revision, and the
  record says which commit it couldn't take; where none reads, the stock
  runs (`temper-dir-stock.md`).
- **The check before landing** (4): a change into a landing branch that
  touches temper's method waits for temper's own judgement of the tree
  that will land: under the queue its head once up to date, under the
  turn the candidate. A fault refuses with its file and line, and is
  blamed as a gate's failure is: on the change whose tree brought it,
  which repairs; one the tree below already had is held for a person,
  and repairs nothing. No landing rule or setting removes it.
- **A repository's own revision** (3.1): each writable repository's
  `.temper/`, read at its own landing branch by the same rules, kept as
  a record of its own holding its `ci.toml`, or its verified absence.
- **Guarded from the base** (`guards.md`): every guard a change is
  judged by is the home's last good revision's, never the change's own.
- **The owners' sign-off** (5): `[landing] sign_off` in the home's
  `.temper/landing.toml`, on in the stock; where it is in force, a
  change touching `.temper/`, hooks included, also waits for one owner's
  approval, on the forge or in Needs you, where temper asks the
  project's owners (5.1) and admits an answer only from a person who
  owns the project (5.2). Owners turn it off by a landing, which the
  sign-off in force covers, or in the project's settings where the home
  holds no `landing.toml`. A change of `ci.toml` still waits for an
  owner on every forge. Whether it touches `.temper/` is read from the
  walk of its trees (`tree-walk.md`).
- **A project without temper's method** in its home runs as it does
  today: its read records that it holds none, and no change of it is
  checked (4).

## 2. The read

- **Of the home's landing branch:** the project's home repository
  (`change/branch-path.md`, section 1), at a tip of the branch its
  record names `landing` (`adoption.md`, 12). Where what asks for the
  read names no tip, a `Read::Branch` gives it first. Then the forge
  reads `.temper/` at that commit as `../../protocol/temper-dir.md`,
  2 says, through its client, each answer at that commit and that path,
  and judges it (8 there) as the home's, against the deployment's
  charters the root last gave it (8.1 there), as the check before
  landing judges a tree (4).
- **Whole or none:** a read the forge refuses or fails, or answers for
  another commit or path, is no read. It changes no revision; the
  record says so (3). A read that would add a project past the
  `forge.judge_projects` revision room is refused, naming the table and
  its configured count; the revisions last read stay.
- **Tried again:** after a read that failed, at the next trigger, and,
  where the forge failed it, once more after the forge client's
  `backoff`, as a follow's baseline read is (`follows.md`), until one is
  taken. A tree that judges with a fault is no failure of the read: it
  is read again only at a trigger.
- **One read per project at a time:** a trigger while one is in flight
  reads once more when it ends, at the landing branch's tip then, as
  the CI workflows' read does (`adoption.md`, 11).
- **When:**
  - **at adoption,** once an adoption that makes the repository the
    project's home, or keeps it so, is saved and taken, not one the
    root's seeding of its party rolls back (`adoption.md`, the act of 9
    alike);
  - **at a move of the home's landing branch,** watched where the home
    holds temper's method, whose landing's files (`topics.md`, 1.1)
    name a path under `.temper/`, or aren't known (the comparison
    refused, past its bound, or not made), or whose comparison has
    `behind` above 0: a rewind or a branch moved past its tip, whose
    files from the merge base say nothing of what went. A move someone
    else made is a landing as temper's own merge is. A home without
    method gets no watch of its own: a first `.temper/ways.toml` added
    outside temper is read at the next engine start or the next landing
    temper already sees on that home;
  - **when the project's home changes:** a repository made its home is
    read at its adoption (above); a home released, or on a forge that
    ended, leaves the project with no home and nothing to read, and its
    record stays as it was read (3);
  - **at an engine's start,** once the forge has restored its state and
    catches up (`keeping-up.md`, 1), each project with a home is read
    once, at its landing branch's tip, trusting no mark held in memory.
- **Each writable repository's own,** too: the read of 3.1, by these
  rules, at that repository's own landing branch.
- **Nothing else is read:** no other branch, no repository but the
  project's writable ones, and never a context repository's `.temper/`.

## 3. The repository revision

- **A record of the project's own** in the store, one per project,
  `DotTemperRevision`, a forge family (`../../protocol/store.md`, 2):
  - `project`;
  - `number`, from 1, and 0 before the project's first good read;
  - `home`, the repository it was read from, by its forge and id;
  - `commit`, the commit whose read made `number`;
  - `method`, whether that tree holds temper's method
    (`../../protocol/temper-dir.md`, 2);
  - `files`, the method's files that read gave, each a path and its
    bytes, within the judgement's bounds;
  - whether the tree lists `.temper/hooks/deliver`, default false in a
    row from a layout that did not retain it; this is a hint for drawing
    offered ways, not a judgement of whether a hook can run;
  - `observed`, the latest observation it took (below);
  - `roles`, each role from a file of the revision's `.temper/roles/`:
    its name, its task and its file as last applied, empty in a row
    from a layout that did not retain it (`role-files.md`, 2);
  - `refused`, none, or the latest read since that failed or judged with
    a fault: its commit, where one was read; its observation; and its
    words, the first fault written ``PATH:LINE: WHY`` with the count
    past it, or the forge's failure, at most 1,024 bytes.
- **No person sets it:** it is no settings kind and no `temper ctl` act
  writes it. Only a read of the landing branch moves it, so only a
  landing does.
- **A good read takes it:** a tree with no fault, or one that holds no
  temper's method, whatever its hooks (4). The tree is laid on itself
  (`../../protocol/temper-dir.md`, 8), as the landing branch's, so a
  way's line past 160 bytes that landed reads cut, never a fault, and so
  does it in a repository's own revision (3.1). Where its home, `method`,
  `files` or delivery-hook presence differ from the record's, `number`
  moves to the next and the record takes them with the read's commit;
  where they are the same, the revision stands. Either way `observed` moves
  and `refused` clears.
- **The last good revision holds:** a read that failed, or a tree with a
  fault, leaves the good revision as it was
  and sets `refused`. Work started meanwhile takes the last good
  revision; before the first good one there is none. Where no revision
  reads under this build, the project runs the stock
  (`temper-dir-stock.md`, 2).
- **Its warnings, logged once** (`../../protocol/temper-dir.md`, 8): a
  good read whose judgement warns writes each warning in the engine's
  log, ``OWNER/NAME at C12: PATH:LINE: WHY``, C12 the commit's first
  12 hexadecimal digits, where it moves `number` and at the project's
  first good read after each start; a read whose revision stands
  writes none, and nothing stores them.
- **Observations, in order:** each read is stamped, as it starts, with
  the project's next observation, one past any it stamped before, the
  record's `observed` seeding it as the forge restores. An answer is
  taken only where its observation is above the record's `observed` and
  its home is the project's home as it arrives; any other is dropped,
  whatever its commit, so a rewind's read replaces a revision made at a
  newer commit, and a former home's read is never taken.
- **Saved whole,** in the decision that takes a read's last answer: one
  row, written whole.
- **Erased with the project,** when it is released, as its other forge
  rows are; never at a change of home.
- **What its readers take:** the `.temper/` in force
  (`temper-dir-stock.md`, 2 and 3); a project whose record has `method`
  false at its home runs the stock ways (`../../draft/ways-temper-dir.md`,
  5). The root gives jig's core the project's charters from `files` in
  the decision that saves a moved `number`, and at a start
  (`../agent/project-charters.md`, 4), and in the same decision starts,
  amends and ends the project's roles from its role files
  (`role-files.md`, 3); what else reads `files` is the
  ways' design.

### 3.1 A repository's own revision

- **What it is:** for each of a project's writable repositories
  (`adoption.md`, 12), the home among them, its `.temper/` read at its
  own landing branch, the record's `landing`, and judged as that
  repository's (`../../protocol/temper-dir.md`, 8), kept as a record of
  its own in the store, `RepositoryRevision`, a forge family
  (`../../protocol/store.md`, 2):
  - `repository`, by its forge and id, its key; `project`;
  - `number`, from 1, and 0 before the repository's first good read;
  - `commit`, the commit whose read made `number`;
  - `files`, the repository's own files that read gave, each a path and
    its bytes: `.temper/ci.toml`, where the tree holds it, and nothing
    else today;
  - `observed` and `refused`, as the home's record has them (3).
- **By the home's rules:** read whole or not at all, tried again after a
  failure, one read per repository at a time, each stamped with the
  repository's next observation, an answer taken only where its
  observation is above the record's and the repository is still one of
  the project's writable ones as it arrives, and saved whole in the
  decision that takes a read's last answer (2, 3).
- **When:** at an adoption that makes the repository one of the
  project's writable repositories, once it is taken; at a move of its
  landing branch whose landing's files name a path under `.temper/`, or
  aren't known, or whose comparison is behind, watched where the record
  holds `ci.toml`, and where it doesn't, read at the next start or at
  the next landing temper already sees on it, as a home without method
  is (2); and at an engine's start, once the forge has restored and
  caught up, each writable repository once, at its landing branch's
  tip. The home's two records are read each by its own read.
- **A good read takes it:** a tree with no fault, or one that holds no
  `ci.toml`, whatever its other faults. Where its `files` differ from
  the record's, `number` moves to the next and the record takes the
  read's `commit` and `files`; where they are the same, the revision
  stands. Either way `observed` moves and `refused` clears.
- **Absent, unread and refused are three things:** `number` 0 is unread,
  and the repository has no gates or tiers before its first read; a good
  revision without `ci.toml` is its verified absence, and it has none
  then too; a read that fails, or a tree holding `ci.toml` that judges
  with a fault, keeps the last good revision, file or absence, and sets
  `refused`.
- **Room:** at most one row per adopted repository, within
  `forge.repositories`, so no read is refused for room.
- **Erased with the repository,** at its release or its project's, as
  its other forge rows are. A repository no longer writable keeps its
  row, is no longer read, and its file is taken at no start.
- **What its readers take:** the forge, at its start and as it takes a
  revision, and the clients' rows (`../landing-settings.md`, 1.4).

## 4. The check before landing

- **What it covers:** a change into the landing branch of one of the
  project's writable repositories (`adoption.md`, 12), where the probe
  below finds method and the walk of its trees (`tree-walk.md`, 2 and 3)
  touches it, by the paths it gives:
  - **the method:** a path is `.temper/ways.toml` or
    `.temper/areas.toml`, or under `.temper/ways/` or
    `.temper/charters/`; always covered;
  - **`ci.toml`:** else a path is `.temper/ci.toml`, its removal and a
    rename away included, since the walk gives both paths of a rename;
    always covered, in the home and in every other writable repository
    alike;
  - **`.temper/` alone:** else a path is under `.temper/`; covered where
    the tree that will land holds temper's method, as its listing of
    `.temper/` says;
  - **unknown:** else the walk didn't read `.temper/` whole (past its
    budget, `tree-walk.md`, 4); covered where the tree that will land,
    or the base's tip, holds temper's method or `ci.toml`;
  - **nothing:** else; never covered. A walk that failed gives no
    category: the change waits, as for a read that fails (below).

  A change into any other branch isn't covered either: a goal's branch
  lands whole as the change that lands it into the landing branch
  (`branches-closer.md`, section 1), and is checked then.
- **Probe before comparing:** the step that could decide a queue merge
  or admit the change to a turn reads whether the change's head or its
  base's tip holds method, and whether each holds `ci.toml`, pinned to
  those commits, from the one listing of `.temper/` each. It keeps the
  result in memory by head and base, never in the store. If neither
  holds method or `ci.toml`, the change is not covered and the check
  walks nothing, even if either was present at the merge base. If
  either holds one, walk and apply the categories above. A failed probe waits and is
  read again at the next step; it never refuses or repairs and is never
  taken as absence. The probe makes no start or timed reads.
- **Read once per pair:** the walk is made where a step may decide on
  it, from the change's merge base at readiness and from the pinned base
  tip at a merge (`tree-walk.md`, 2), and kept and joined by its pair in
  the forge's working set (`tree-walk.md`, 5), so a pair is walked once.
- **The tree that will land:**
  - **under the queue,** the change's head once it contains the base's
    tip: a covered change is made up to date first, whatever its rules
    say (`change/gates.md`, 2, `requires`), then its head is judged;
  - **under the turn,** the candidate the turn will move the landing
    branch to, against its tip read afresh (`../../landing-turn.md`,
    1). The change's own step judges its head first, before it joins a
    turn, so a fault of its own is found while it can repair.
- **A pass** is a judgement with no fault, or of a tree holding no
  temper's method, naming the head, the base's tip and the commit
  judged. A step whose head or base tip differs has none, and its
  merge's evidence says the check is still to pass. The pass is kept
  in the forge's working set beside the change's review facts, never
  stored: after a restart the tree is judged again.
- **Then it may land:** the step that decides a merge reads its facts
  afresh, and asks the merge only where its evidence says the check
  doesn't cover it, or passed at that step's head and base. It is observed as up to date
  is (`change/gates.md`, 2): a base that moves between that decision and
  the merge lands on a tip the check didn't judge, and the read after
  that landing judges the tree landed, the last good revision holding
  where it fails (3).
- **Temper's own:** it holds whatever the landing rules and jig's
  requirements ask, enforcing or not, and whatever a task's authority
  grants. No rule's removal and no setting turns it off.
- **Whose a fault is,** the gates' way (`../landing-search.md`, 1): a
  fault is the change's whose tree, laid on a tree that judges with no
  fault, judges with it; where the tree below faults already, no
  change's diff explains it. So a judgement that faults is followed by
  one of the tree it was laid on, against the same deployment's
  charters, read as the tree that will land is: pinned to its commit,
  kept by commit in the forge's working set, never stored, read again at
  the next step where its read fails. Where the deployment's charters
  move between the two, both are judged again.
- **Laid on the tree below:** the tree that will land is first judged
  laid on nothing, since the tree below is not read yet (the base's tip
  under the queue and before a turn, the round's base under the turn).
  Where that faults, the tree below is judged laid on itself,
  and where it has no fault, the tree that will land is judged again
  laid on it: a way's line past 160 bytes faults then only in a file the
  change wrote (`../../protocol/way-file.md`, 2), and only that
  judgement's faults count. With none left, the check passes. A
  search's probe is judged laid on the round's base.
- **A fault at the change's own head,** under the queue or before a
  turn: the base's tip is judged. Where it judges with no fault, a
  repair, its reason the check's words, ``temper's check of .temper/ at
  COMMIT:`` and then each fault, ``PATH:LINE: WHY``, one per line, with
  the count past them; counted against the change's repairs as any
  repair is (`change/repairs.md`). Where it faults too, the fault is
  inherited (below).
- **A fault at the turn's candidate:** the round's base, the train's
  tip, is judged; where it faults, the fault is inherited (below). Else
  the members that changed `.temper/` are those whose own walk
  touches the method or `.temper/`, or is unknown, and the units holding
  them the suspects:
  - **one suspect unit** is blamed;
  - **several** are searched as a gate's red is
    (`../landing-search.md`, 3 and 4): a probe at the middle boundary
    between the highest known to judge with no fault and the lowest
    known to fault, boundary 0 the round's base and the candidate the
    top, each probe a judgement of the tree at that boundary's prefix in
    place of a gate's dispatch, one at a time; only a suspect unit's
    boundary is probed, a boundary of a unit with no suspect taking the
    verdict of the one below it. Once a boundary with no fault and one
    that faults are a suspect unit apart, that unit is blamed.
- **The blamed unit:** each of its members that changed `.temper/`
  leaves the turn, `TemperDir`, and its change repairs, its reason
  ``temper's check of .temper/ at RED, above GREEN:`` and then each
  fault at RED, as at the own head; RED the faulting boundary's prefix,
  GREEN the one below, the round's base where that is boundary 0. Its
  other members leave with it, as a unit's do (`../landing.md`, 4.3).
  The round lands nothing and ends, since the gates proved its candidate
  alone, and the next round stacks the members still in the landing
  (`../landing-prepare.md`, 1.1).
- **An inherited fault,** one no change's diff explains: the change, or
  under the turn each member that changed `.temper/`, holds for a
  person, no repair asked and none counted, the hold's words
  ``temper's check of .temper/ at BASE, the tree this change lands on,
  found faults no change here made; mend the base, then release:`` and
  then each of the base's faults, as a repair's; BASE the commit judged.
  Under the turn the round goes on without them, as a member refused by
  a gate leaves (`../landing-turn.md`, 1). A release takes the change
  back to its step, which judges again.
- **A read that fails:** the change waits, the check still to pass, and is read again
  at its next step. It never lands on a read that failed, and never
  repairs for one.
- **A project without temper's method:** where neither tip holds method
  or `ci.toml`,
  a change touching `.temper/` alone, its hooks among them, is not
  covered and lands without the check judging it; the check walks
  the trees only for the owners' sign-off where it is in force (5). A
  change introducing method or `ci.toml` is still checked before landing.
- **Judged by the gates before it:** a change of `ci.toml` is gated by
  the gates and tiers its repository runs at this start, never by its
  own file (`../landing-settings.md`, 1.4).
  Hooks are checked where they run (`../../protocol/hooks.md`, 2.2 and
  4.3).
- **Two parts:** what this section says is the check's `.temper/` part.
  Its second part, a goal's `.goal/` (`goal-plan.md`, 5), covers a
  goal's landing whose goal holds its own `.goal/`, and shares this
  part's probe, pass and decision: a change either covers waits for both
  to pass at its head and base.

### 4.1 A batch, judged before it's written

The read `WaysBatch` (`../../client/forge/records.md`, 13) draws a
client's pending edit of the project's ways before any change holds it,
so that what a page accepts is what lands:

- **Laid over the last good tree:** the home's last good revision's
  files (3), each of the batch's files in place of the file at its path
  or added beside them, and `.temper/ways.toml` the last good one with
  its root `offer` and `default` the batch's, written in their form
  (`../../protocol/temper-dir.md`, 3.1), or, where the tree holds none,
  one holding those two keys alone. A file the batch doesn't name keeps
  its last good text; one the batch's `offer` no longer names is judged
  as a way's file `offer` doesn't name.
- **The stock's files where it takes a stock way:** then, for each name
  of the batch's `offer` whose way's file neither the batch nor the last
  good tree holds, the gallery's built way of that name
  (`../../protocol/way-gallery.md`, 2), the stock four among them: its
  way's file and its own charter files, whole, each at a path the tree
  so far lacks; and for each charter a way of the composed tree names
  whose file the tree lacks, the deployment's charter of that name with
  the stock's text, its words without its overlay's in the charter
  file's form, as `temper ctl charter copy` writes it. So a batch is
  composed as `temper ctl way copy` copies (`../../client/ctl/ways.md`,
  3), and the tree judged is the tree a change writes
  (`change/written.md`, 3). A name the gallery has no built way of, and
  a charter the deployment lacks, add nothing, and the judgement says
  what is missing. The stock's texts are the deployment's charters as
  Jig's current settings hold them, read when a batch is composed. The
  forge keeps no copy. A chat's copy is composed by the same steps, from
  its own tree (`../copies/ways.md`, 3).
- **Judged as a landing's tree is:** the one judgement of this section,
  its ways' nested-path bound among it (`../../protocol/way-file.md`,
  9), given the composed files, the home and the deployment's charters
  as the root last gave them. Its faults are the judgement's, at most 16
  with the count past them, each as `FILE:LINE: why`; those in a way's
  own file are that way's, and the rest the batch's.
- **Drawn way by way:** each name of the batch's `offer`, in order, its
  path derived as an offered way's is (`change/branch-path.md`, 2.1, *A
  way offered*) from the composed tree, where its own file has no fault
  and the composed `ways.toml` reads; its faults and no path otherwise.
  The exits the batch leaves are the chat's exits of the composed
  `offer`'s ways that read, by the one function a chat's copy takes its
  exits from (`../../protocol/way-file.md`, 4.4), in `offer` order; none
  is legal.
- **Refused whole,** as an answer with no row and one fault, where the
  project has no home, ``.temper/: this project has no home
  repository``, or the home's `.temper/` is unread,
  ``.temper/: the home's tree isn't read yet``.
- **Nothing kept:** the read stores nothing, marks no subject and starts
  nothing; the batch lands only by a change, the one `WriteWays` writes
  from it (`change/written.md`), judged again by this section's check.

## 5. The owners' sign-off

- **In the file:** `[landing] sign_off`, a boolean of the home's
  `.temper/landing.toml` (`../../protocol/landing-file.md`, 4), on in the
  stock (`../../draft/project-as-code.md`, 4.1). The forge reads this guard
  at each step from the revision in force (`guards.md`, 1 and 3). Owners
  turn it off by a landing, and the change that turns it
  off is covered by the sign-off it turns off: it waits for an owner's
  approval as any covered change does, so whether a guard holds at all
  stays the owners' choice (`../../draft/archive/temper-dir-settings.md`,
  section 2), made under the sign-off.
- **Without the file:** where the home's last good revision holds no
  `landing.toml`, the stock's sign-off holds, on
  (`../landing-settings.md`, 1.5); owners turn it off by landing a file
  that says so. Kind 4, which held it before, is retired
  (`../../protocol/configuration/settings-kinds.md`, 1).
- **In force wherever it is on:** on, it holds on each of the project's
  writable forges, the playground's included and one where no owner has
  an account, since an owner signs in temper (5.1): the sign-off alone
  decides, the owners' choice of whether the method's and `.temper/`'s
  changes wait at all (draft-9, 2026-12-01, making
  `../../draft/archive/owner-sign-off.md`, 4.4 explicit: a limit to forges where
  an owner has an account was only ever about who could sign). Where no
  person owns the project, a covered change holds (5.2). On is never
  refused.
- **What it covers:** a change into the landing branch of one of the
  project's writable repositories (`adoption.md`, 12) whose walk
  (4) touches any path under `.temper/`, hooks included, whether or not
  either tip holds method; or whose walk didn't read `.temper/` whole,
  where its head or its base's tip holds `.temper/`. The probe (4) reads,
  beside method, whether each tip holds `.temper/`; where the sign-off is
  in force and either does, the walk is made, kept by its pair as the
  check's is, whatever method holds.
- **A covered change** also waits for one owner's sign-off (5.3): an
  approval on the forge by a person holding the project's owner role,
  counted as requirement 4 counts one (`change/gates.md`, 2): role owner,
  one person, `clean`, so temper's own update before the check keeps it;
  or an owner's approval in temper of the change's ask (5.1), at its
  head. An owner's request for changes at such a head, on the forge or as
  the ask's "cannot do it", repairs (5.3); temper's writer, an unmapped
  account, a service and a person of another role count for nothing.
  - **Under the queue,** it is waited for where a covering rule's
    approval is, the change waiting out of its queue while short
    (`queues.md`).
  - **Under the turn,** each covered member's is judged as a rule's
    approval is judged for a member (`../../landing-turn.md`, 1).
- **Not a rule:** it takes no rule's slot and no path set, and holds
  whatever the rules in force ask.
- **Off, the rules in force alone guard `.temper/`:** a rule by path
  naming `.temper/` is how owners ask for a person meanwhile
  (`../../draft/ways-temper-dir.md`, 6), but for `ci.toml`, below.
- **`ci.toml` always waits for an owner:** a change covered by its
  `ci.toml` (4) waits for one approval by a person holding the
  project's owner role, counted and waited for, under the queue and
  under the turn, as an approval is above, whatever the sign-off says,
  so that no landing by an agent alone removes or loosens a gate or a
  tier. A change covered by the method or by `.temper/` alone, and not
  by `ci.toml`, waits for one only where the sign-off is in force. It
  waits on every forge, the playground's
  included: an owner with no account there signs in temper (5.1), so the
  judgement refuses no `ci.toml` for want of one.
- **Where no person owns the project,** no one can sign: a covered
  change holds, and asks no one (5.2).

### 5.1 The ask

- **When:** at a step of a covered change that waits for an owner's
  sign-off, under the queue or before it joins a turn, where none counts
  at its head (5.3): the step opens the change's ask, unless one is open
  for that head.
- **What:** one person task, a delegate of the change's task, addressed
  to role 0 of the change's project, with jig's approval contract
  (`jig/docs/design/domain/people/README.md`, section 7): the state it
  asks about is the project, the repository, the change and its head,
  bytes the core compares and never reads, and its part the change's
  procedure. The procedure makes it, never the change's run, so jig
  admits it within the project's ceilings whether or not the change's
  own delegation reaches role 0, as it doesn't for a goal's change
  (`jig/docs/design/domain/authority.md`, 6.3, *A procedure's approval
  ask*). Its words:

  ```
  Approve this change's landing as an owner?

  "TITLE" touches WHAT. Its head is HEAD, pull request #N.
  ```

  TITLE the change's title, HEAD its head at 12 hexadecimal digits, N its
  pull request's number, and WHAT the first that holds (a change with no
  pull request ends `Its head is HEAD, on BRANCH.`, BRANCH its own,
  `change/direct.md`, 5):
  `.temper/ci.toml, which decides the project's gates and tiers`;
  ``temper's method in .temper/: PATHS``; ``.temper/: PATHS``; or, where
  the walk didn't read `.temper/` whole, `more than temper could read
  through, so it may touch .temper/`. PATHS are the walk's first three
  changed paths there, in byte order, with ``and N more`` past them.
- **One at a time:** the change's row keeps its ask, `owner_ask`: the
  task's number and revision, the head it asks about and its opening,
  saved in the decision that learns the task's number. A step finds its
  open ask before it opens one: the link, else a live delegate of the
  change's task that is a person task with an approval contract whose
  state names this change, which it links; so a restart or a retried
  decision opens no second.
- **Withdrawn** in the decision that supersedes it, which clears the
  link and cancels the task, its reason saying which: a new head, from
  an update, a repair or a resolution; the change landing, ending, or
  leaving its landing for good; an approval on the forge counting first;
  no person owning the project (5.2); or the sign-off in force no
  longer covering it (`guards.md`, 3). A change that only leaves a
  turn and stays eligible, or is held for anything else, keeps its ask.
- **Out of the line:** a change waiting on its ask holds no queue place
  and no turn slot, as a change short of a sign-off waits out of its
  queue (`queues.md`).
- **Its answer is news** for the change, which steps on it (5.3). The
  end of an ask the change cancelled is none.
- **Shown:** Needs you shows the ask as any person task with an
  approval contract, with the approve and "cannot do it" answers clients
  offer for one; no page changes. The change reports a `sign-off` wait
  naming the owners' sign-off and the ask (`waits.md`, 2 and 4), which
  `change show` prints in place of a queue place it doesn't hold
  (`../../client/ctl/areas-forges.md`, 1).

### 5.2 Who may answer

- **At the take and the answer:** the root admits a take or an answer
  of an ask only from a person, not a service, holding role 0 in the
  change's project at that moment. Anyone else is refused as jig refuses
  a party the task isn't addressed to, before the task is held or
  answered: a party that took it and has since lost the role, a service
  holding role 0, and whoever a pass-up reached without it.
- **Through pass-up:** a stalled ask is offered on as jig offers any
  person task (`jig/docs/design/domain/people/README.md`, section 7), and
  the same check holds for whoever it reaches.
- **No person owns the project:** at a step that would open an ask, or
  that finds one open, where no person holds role 0 in the project, the
  change holds, with no ask open, its words ``no person owns project
  NAME, so no one can sign this change's landing, which touches WHAT;
  make a person its owner, then release``, NAME the project's and WHAT
  as the ask's. A release steps it again.
- **At admission:** the merge's judgement reads the change's sign-off in
  temper again, and counts it only while its person is a person holding
  role 0, under the queue and under the turn. One that no longer counts
  leaves the change short, and its next step asks again.
- **The guard stays the owners':** no agent, procedure, service or
  temper's writer on the forge can sign, so no landing by an agent alone
  loosens a gate.

### 5.3 What counts

- **Either:** an approval on the forge (5), at the head or one its clean
  updates led through; or an owner's approval of the ask's state, at
  exactly that head. A new head asks again. A change with no pull request
  has the ask alone (`change/direct.md`, 5).
- **Once:** jig admits an answer once, naming the task's revision, while
  the ask is live; one for an ask withdrawn is refused as ended, before
  it can sign or repair.
- **The approval is recorded** with the change: its person, the head it
  approved and the answer's time, a `SignOff` on the change's row,
  `owner_signed`, saved with it and cleared by a new head. It counts for
  this guard alone, never for a rule's approval, and the decision that
  admits the merge keeps it among the change's sign-offs as the forge's
  counted ones are kept (`change/gates.md`, 2, *Sign-offs kept at
  landing*), shown where they are. From the answer on, the change's
  panel shows it among its sign-offs, beside its approvals, and once
  the merge is admitted the sign-offs kept for it
  (`../../client/forge/records.md`, 4, `signed`), so `change
  show` names who signed, at which head and when, before the landing
  and after it.
- **"Cannot do it"** is a request for changes: the change repairs, as an
  owner's request for changes on the forge repairs, its reason a
  `Repair` of its own, `owner`, at that head, the owner's words kept on
  the change's row beside it, `owner_words`, at most 4,096 bytes, cut at
  a character's end, as the check's fault keeps its words; its brief
  says an owner asked for changes to this landing in temper, at that
  head, and gives the words.
- **A request for changes wins:** at the same head, an owner's request
  for changes, on the forge or in temper, stands over an approval from
  either.
- **Under the turn:** a member's sign-off at its head, from either
  source, covers what that head brings to `.temper/`; a resolution that
  edits `.temper/` is a new head of its member, which asks again.

## 6. Upgrades

- **The store:** `DotTemperRevision` is a new family of the forge's,
  registered as `../../protocol/store.md`, 2 registers each, and no
  version moves. A store an earlier build wrote holds no row of it, and
  each project with a home is read at the engine's first start.
- **Kind 4's `temper_dir_sign_off`** is read by no one: kind 4 is
  retired, every field of its record dropped by its tombstone, so a
  stored value decodes empty (`../../protocol/configuration/settings-kinds.md`,
  1). No version moves (`CODING.md`, 1).
- **The landing's row** gains a leave, `TemperDir`, with its red and
  green prefixes, appended to the union (4); an older build refuses to
  open a store holding one, as for the change's `Repair` below.
- **The change's row** gains a reason of its `Repair`, the check's
  fault with its bounded words, appended to the union, and the fields 4
  keeps, each added with its default; the store's family keeps its
  version and the plan its fingerprints derive converts a row
  (`CODING.md`, 1). Only a covered change's fault writes the reason. An
  older build refuses to open a store holding one, naming its value
  type and count, before writing: going back past this build then takes
  the previous generation, as a listing's link does
  (`../../protocol/temper-dir.md`, 8).
- **No wire moves:** nothing new crosses between the engine, its
  workers and their agents, and the clients' wire carries nothing new
  (8).
- **dev.fabrig.ai:** fabrig's `.temper/` holds hooks alone, so its
  record says it holds no temper's method and none of its changes is
  covered by the check (4). Project 2 runs with the sign-off off, so
  only a change of `ci.toml` asks its owner, in Needs you or on the
  forge (draft-9, 2026-12-01).
- **A repository's own revision** (3.1) is a new family of the forge's,
  registered as `DotTemperRevision` is, and no version moves. A store an
  earlier build wrote holds no row of it: each writable repository is
  read at the first start, and has no gates or tiers until a revision
  holding `ci.toml` is taken (`../landing-settings.md`, 1.4). fabrig's repositories hold no `ci.toml` until a landing adds
  one, so each reads as a verified absence, and none of their changes is
  covered by it.
- **On every forge** (5): a project whose sign-off is on, the default,
  asks its owners on the playground's forge and where no owner has an
  account too, where an earlier build let a change touching `.temper/`
  land unasked; its stories answer the ask (draft-9, 2026-12-01).
  Nothing stored or sent moves for it.
- **The ask and the sign-off in temper** (5.1, 5.3): the change's row
  gains `owner_ask`, `owner_signed` and `owner_words`, each added with
  its default, none, and its `Repair` a reason, `owner`, appended to the
  union, as
  for the check's fault above; the store's family keeps its version and
  the plan its fingerprints derive converts a row. A store an earlier
  build wrote holds none: a change already waiting for an approval on
  the forge is asked at its next step, and an approval already given on
  the forge still counts. An older build refuses to open a store holding
  an `owner` repair, as for the check's; going back across this build
  takes the user's word, as any breaking redeploy does.
- **The ask crosses no new wire:** it is an ordinary person task with an
  approval contract, which earlier clients show and answer; no worker
  message changes.
- **`ci.toml` no longer refused for want of a signer:** a revision a
  build before this one refused for it (`../../protocol/ci-file.md`, 5)
  is taken at the next read of a tree holding it, so the repository's
  gates and tiers become the file's.
- **`areas.toml`** (`../../protocol/areas-file.md`) is a method file: a
  home's revision keeps its bytes among `files`, and a home holding it
  alone holds method, both by rows of today's layout. fabrig's home holds
  none, so its revision reads as before.
- **A way's line past 160 bytes** (`../../protocol/way-file.md`, 11): a
  home whose landing branch holds one is read laid on itself and keeps
  its revision; a covered change is refused for it only where it writes
  that file (4). Nothing stored or sent moves for it here.

## 7. Testing

The forge domain's focused tests, over the fake forge, with fuzzy where
it says; a story crossing the root in temper's world.

- **The read:** read at adoption, at an engine's start and at a move
  touching `.temper/`, unknown or behind, and not at a move touching
  nothing of it; a trigger in flight read once more; an answer for an
  older observation or a former home dropped; a failed read keeps the
  revision and records `refused`, a good one after it clears it; the
  same files keep the number; a tree past the bounds is a fault.
- **The queue:** a covered change, not up to date under a rule asking
  neither, is updated and then judged; a fault repairs with its words;
  a base that moves after a pass is judged again; a change touching
  nothing of `.temper/` reads nothing past its walk's root pages; a read that
  fails waits; a fault the base's tip has too holds the change, no
  repair asked or counted, and a release judges it again.
- **The turn:** a covered member's candidate judged; one suspect unit
  blamed with no probe, its members that changed `.temper/` repairing
  at the candidate above the base; three suspects searched, the one
  whose prefix first faults above one with no fault blamed and the
  round ending unlanded; a base that faults holds the suspects, repairs
  none and lands the rest; a member's own fault repairs before it joins.
- **The sign-off:** on in the stock, off where the base's `landing.toml`
  says so, and on, the stock's, where it holds none; off,
  waits for nothing; on, it waits on every forge, the playground's and
  one where no owner has an account included, for an owner's approval
  at the head or one a clean update carried, for a method change and
  for a hooks-only change in a project without method alike; an owner's
  request for changes repairs; on is accepted on a playground's forge.
- **The ask:** a covered change short of a sign-off opens one ask,
  addressed to role 0, its words naming what it touches, and reports a
  `sign-off` wait naming it; a restart or a retried step opens no
  second; a new head withdraws it and asks again; an approval on the
  forge counting first withdraws it; landing, ending or leaving the
  landing withdraws it, and a change that only leaves a turn keeps it.
  An owner's approval in Needs you lands the change, kept among its
  sign-offs; "cannot do it" repairs with the owner's words; a request
  for changes on the forge at that head wins over an approval in temper.
  A take or answer by a maintainer, by a service holding role 0, or by
  an owner who lost the role is refused; an owner who lost the role
  after answering leaves the change short at admission. A project with
  no person in role 0 holds the change, with no ask.
- **A landed line past 160 bytes:** a home whose landing branch holds a
  way's file with a 161-byte line reads with no fault, its revision
  taken; a covered change touching another file passes, under the queue
  and the turn; one writing that file and keeping the line repairs with
  its fault's line, and under the turn its unit is blamed, the probes
  below it judged with no fault.
- **Fuzzy, the blame:** turns of up to `forge.landing_members` members, each
  changing `.temper/` or not, over a base that faults or not: a repair
  goes only to a unit whose prefix faults above one that doesn't, and
  none where the base faults.
- **A repository's own revision:** two writable repositories on
  different landing branches read independently of each other and of
  the home's record; a good read with `ci.toml`, one without it (a
  verified absence, `number` above 0) and none yet (`number` 0) told
  apart; a tree holding `ci.toml` with a fault keeps the last good
  revision and sets `refused`; a tree without it is good whatever its
  other faults; a move touching `.temper/ci.toml` reads it again, one
  touching nothing of `.temper/` doesn't; the home's ways and charters
  unchanged by it.
- **`ci.toml` covered:** a change adding, editing, deleting or renaming
  it away is covered in a repository holding no method; one touching
  neither it nor method is not; a covered change waits for an owner's
  approval with the sign-off off, under the queue and the
  turn; on the playground's forge, and where no owner has an account,
  an addition, an edit and a removal each wait for an owner as anywhere,
  and the judgement refuses none of them for want of a signer.
- **Fuzzy:** triggers and answers in any order, with failures, delays
  and restarts: the record is the judgement of the latest observation
  taken, `number` never goes back, and a dropped answer changes nothing,
  for the home's record and a repository's own alike.

## 8. Later

- **Seen by a person:** the revision and its refusal on the clients'
  wire and the pages, and the check and the sign-off on a change's
  panel, with the pages' pass (`../../draft/ways.md`, section 12).
  Until then a change repairing on the check's fault shows on its panel
  at `gating`, as one waiting for its gates: the clients' wire names no
  repair's reason for it (`../../client/pages/task.md`, the change's
  panel), and a wrong one (CI, a gate, a review) would mislead.
- **The sign-off among a landing's kept sign-offs**
  (`change/gates.md`, 2).
- **A rename out of `.temper/`:** both forges' comparisons give a
  renamed file at its new path alone, so a change that only moves a
  file out of `.temper/` touches nothing of it by its paths; the read
  after its landing judges the tree, and the last good revision holds.
  `ci.toml` alone is covered so, by the probe's two listings (4).
