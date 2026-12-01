# A repository's `.temper/`, read and guarded

Provisional, 2026-11-28, from `../../draft/ways-temper-dir.md`, sections
1, 5 and 6 (`../../draft/ways.execution.md`, W2). How the forge reads
the home repository's `.temper/` at its landing branch's tip and keeps
it as the project's repository revision, how it checks `.temper/`
before a change lands, and the owners' sign-off. Revised 2026-11-30
from `../../draft/temper-dir-settings.md`, sections 3.1, 3.4 and 6
(`../../draft/temper-dir-settings.execution.md`, S1): each of a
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
  record says which commit it couldn't take.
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
- **The owners' sign-off** (5): a project setting, on by default; where
  an owner can sign, a change touching `.temper/`, hooks included, also
  waits for one owner's approval on the forge. Owners turn it off in
  the project's settings, but a change of `ci.toml` still waits for an
  owner wherever one can sign.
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
  - `observed`, the latest observation it took (below);
  - `refused`, none, or the latest read since that failed or judged with
    a fault: its commit, where one was read; its observation; and its
    words, the first fault written ``PATH:LINE: WHY`` with the count
    past it, or the forge's failure, at most 1,024 bytes.
- **No person sets it:** it is no settings kind and no `temper ctl` act
  writes it. Only a read of the landing branch moves it, so only a
  landing does.
- **A good read takes it:** a tree with no fault, or one that holds no
  temper's method, whatever its hooks (4). Where its home, `method` or
  `files` differ from the record's, `number` moves to the next and the
  record takes the read's `home`, `commit`, `method` and `files`; where
  they are the same, the revision stands. Either way `observed` moves
  and `refused` clears.
- **The last good revision holds:** a read that failed, or a tree with a
  fault, leaves `number`, `commit`, `method` and `files` as they were
  and sets `refused`. Work started meanwhile takes the last good
  revision; before the first good one there is none.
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
- **What its readers take:** a project whose record has `method` false
  at its home runs the stock ways (`../../draft/ways-temper-dir.md`,
  5). The root gives jig's core the project's charters from `files` in
  the decision that saves a moved `number`, and at a start
  (`../agent/project-charters.md`, 4); what else reads `files` is the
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
  and the repository runs by kind 5 as before its first read; a good
  revision without `ci.toml` is its verified absence, and it runs by
  kind 5 too; a read that fails, or a tree holding `ci.toml` that judges
  with a fault, keeps the last good revision, file or absence, and sets
  `refused`.
- **Room:** at most one row per adopted repository, within
  `forge.repositories`, so no read is refused for room.
- **Erased with the repository,** at its release or its project's, as
  its other forge rows are. A repository no longer writable keeps its
  row, is no longer read, and its file is taken at no start.
- **What its readers take:** the forge's start, and the root's judgement
  of kind 5 and the clients' rows (`../landing-settings.md`, 1.4).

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

## 5. The owners' sign-off

- **A project setting:** kind 4's `temper_dir_sign_off`, a boolean, on
  by default, taken at the next start as kind 4's members are
  (`../landing-settings.md`, 1.1). Owners turn it off there, by any
  entrance a kind 4 member takes; no file of `.temper/` names it, so no
  landing turns it off, whether a guard holds at all being the owners'
  (`../../draft/temper-dir-settings.md`, section 2).
- **In force where an owner can sign:** on, it holds on each of the
  project's writable forges where one owner's approval can be given:
  not a playground's forge, which has no accounts, and one where a
  person holding the project's owner role has an account the root knows
  as theirs, temper's writer apart. The root judges it, for
  each project and forge, at the start that takes kind 4, and gives the
  forge those it holds on; elsewhere the sign-off asks nothing, and a
  change lands as with it off. On is never refused: kind 4 is set
  whole, on its default, so refusing on would refuse every change of
  kind 4 where no owner can sign.
- **What it covers:** a change into the landing branch of one of the
  project's writable repositories (`adoption.md`, 12) whose comparison
  (4) touches any path under `.temper/`, hooks included, whether or not
  either tip holds method; or whose comparison isn't whole, where its
  head or its base's tip holds `.temper/`. The probe (4) reads, beside
  method, whether each tip holds `.temper/`; where the sign-off is in
  force and either does, the comparison is made, kept by head and base
  as the check's is, whatever method holds.
- **A covered change** also waits for one approval on the forge
  by a person holding the project's owner role, counted as requirement
  4 counts one (`change/gates.md`, 2): role owner, one person, `clean`,
  so temper's own update before the check keeps it. An owner's request
  for changes at such a head repairs, as a rule's approval's does
  (`change/gates.md`, 1); temper's writer, an unmapped account and a
  person of another role count for nothing.
  - **Under the queue,** it is waited for where a covering rule's
    approval is, the change waiting out of its queue while short
    (`queues.md`).
  - **Under the turn,** each covered member's is judged as a rule's
    approval is judged for a member (`../../landing-turn.md`, 1).
- **Not a rule:** it takes no rule's slot and no path set, and holds
  whatever the floor's rules ask.
- **Off, or not in force, the floor alone guards `.temper/`:** a rule by path naming
  `.temper/` is how owners ask for a person meanwhile
  (`../../draft/ways-temper-dir.md`, 6), but for `ci.toml`, below.
- **`ci.toml` always waits for an owner:** a change covered by its
  `ci.toml` (4) waits for one approval by a person holding the
  project's owner role, counted and waited for, under the queue and
  under the turn, as an approval is above, whatever
  `temper_dir_sign_off` says, so that no landing by an agent alone
  removes or loosens a gate or a tier. A change covered by the method or
  by `.temper/` alone, and not by `ci.toml`, waits for one only where
  the setting is on.
- **Where no owner can sign:** a repository on the playground's forge,
  or on a forge where none of the project's owners has an account, can
  take no approval, so the judgement refuses its `ci.toml` itself
  (`../../protocol/ci-file.md`, 5, point 5): a change adding or editing
  it repairs on that fault, and the repository's gates and tiers stay
  kind 5's, its revision refused at any read of a tree holding it. A
  change there that removes or renames it away waits for no approval,
  since no tree holding it was taken.

## 6. Upgrades

- **The store:** `DotTemperRevision` is a new family of the forge's,
  registered as `../../protocol/store.md`, 2 registers each, and no
  version moves. A store an earlier build wrote holds no row of it, and
  each project with a home is read at the engine's first start.
- **Kind 4's `temper_dir_sign_off`** defaults on: the store's and the
  clients' schemas declare it `= true`, so a value at a layout without
  it, dev.fabrig.ai's recorded build's among them, reads on, and a
  value stored with it keeps what it holds, off where a build before
  this one wrote its default. No version moves (`AGENTS.md`, 2).
- **The landing's row** gains a leave, `TemperDir`, with its red and
  green prefixes, appended to the union (4); an older build refuses to
  open a store holding one, as for the change's `Repair` below.
- **The change's row** gains a reason of its `Repair`, the check's
  fault with its bounded words, appended to the union, and the fields 4
  keeps, each added with its default; the store's family keeps its
  version and the plan its fingerprints derive converts a row
  (`AGENTS.md`, 2). Only a covered change's fault writes the reason. An
  older build refuses to open a store holding one, naming its value
  type and count, before writing: going back past this build then takes
  the previous generation, as a listing's link does
  (`../../protocol/temper-dir.md`, 8).
- **No wire moves:** nothing new crosses between the engine, its
  workers and their agents, and the clients' wire carries nothing new
  (8).
- **dev.fabrig.ai:** fabrig's `.temper/` holds hooks alone, so its
  record says it holds no temper's method and none of its changes is
  covered by the check (4). The sign-off, on where project 2's kind 4
  value predates the field, covers each change touching `.temper/` on
  a forge where an owner has an account, which then waits for an
  owner's approval; owners who want them to land as before turn it off
  in project 2's kind 4.
- **A repository's own revision** (3.1) is a new family of the forge's,
  registered as `DotTemperRevision` is, and no version moves. A store an
  earlier build wrote holds no row of it: each writable repository is
  read at the first start, and runs by kind 5 until a revision holding
  `ci.toml` is taken at a start after that (`../landing-settings.md`,
  1.4). fabrig's repositories hold no `ci.toml` until a landing adds
  one, so each reads as a verified absence, and none of their changes is
  covered by it.
- **Who can sign** (`../../protocol/temper-dir.md`, 8.2) is memory alone
  and crosses no wire.
- **`areas.toml`** (`../../protocol/areas-file.md`) is a method file: a
  home's revision keeps its bytes among `files`, and a home holding it
  alone holds method, both by rows of today's layout. fabrig's home holds
  none, so its revision reads as before.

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
  nothing of `.temper/` reads nothing past its comparison; a read that
  fails waits; a fault the base's tip has too holds the change, no
  repair asked or counted, and a release judges it again.
- **The turn:** a covered member's candidate judged; one suspect unit
  blamed with no probe, its members that changed `.temper/` repairing
  at the candidate above the base; three suspects searched, the one
  whose prefix first faults above one with no fault blamed and the
  round ending unlanded; a base that faults holds the suspects, repairs
  none and lands the rest; a member's own fault repairs before it joins.
- **The sign-off:** on by default and off where kind 4 says so; off,
  or on a playground's forge, or where no owner has an account, waits
  for nothing; in force, it waits for an owner's approval at the head or
  one a clean update carried, for a method change and for a hooks-only
  change in a project without method alike; an owner's request for
  changes repairs; on is accepted on a playground's forge.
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
  approval with `temper_dir_sign_off` off, under the queue and the
  turn; a removal on the playground's forge waits for none; an edit
  there repairs on the fault.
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
