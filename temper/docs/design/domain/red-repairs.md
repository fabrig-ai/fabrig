# Red repairs

Provisional, 2026-11-19, from `../draft/after-landing-repairs.md`,
sections 7 and 8, revised 2026-11-30 from the triager-acts draft:
the triager judges, code checks; and revised 2026-12-03 from
`../draft/ways-only.md`, 5.5: a repair starts a way. A red finding (`red-findings.md`) is
the project's triager's (`areas.md`, section 6) to sort: a routine one
gets a repair with no one asked, one that needs a product decision
is escalated to a person (`escalations.md`), a flake is dropped and
wrong blame is moved. A repair is one act for the findings
it settles, starting a piece of work in a way (`ways/README.md`), which judges in its own decision whether the project's
classes let an agent start it, at most `repair_goals` live at once and
`repair_attempts` a finding, and every task a red finding is routed to
is judged at its end by the tier that filed it. What waits is section
11.

## 1. In one page

- **The triager sorts** (section 2): routine, a product decision, a
  flake, or blamed wrongly, in its charter's words; code sorts nothing,
  and checks each act the sort calls: `repair` for a routine red,
  `escalate` (`escalations.md`) for the rest.
- **`blame`** (section 3) moves a finding's blame to a landing the
  landing log holds on the tier's branch, or to none, with why; its
  strength becomes `moved`.
- **`repair`** (section 4) starts one piece of work for one or more red
  findings of one repository, in the way its `way` names or the
  triager's default, as the triager's delegate, in one decision that
  judges the project's routine-repair class, routes each finding to the
  work's root, counts its attempt and writes
  the decision under Decided for you; refused as 4.2 lists, each
  refusal saying what to do. With `answered`, it starts on a person's
  answer instead (4.1).
- **What it would meet** is shown to the finding's holder as it reads
  the finding (`red-findings.md`, section 4, *Read by its holder*), so
  the triager sees a refusal coming.
- **Judged at its end** (section 5): every task a red finding is routed
  to, a repair's root or any other, is judged by its finding's tier. A
  finding the run passes is cleared; one it still fails goes back to its
  holder `new`, with its tests and why; a cancelled task's go back at
  once. A repair's root past `repair_deadline` ends failed.
- **Then a person** (section 6): where the classes ask, past
  `repair_attempts`, or after a cancel, `repair` refuses the finding,
  and the triager escalates it.
- **`[landing]`'s `repairs`** (section 7) turns it on, per project.
- **The stock** (section 9): the classes' routine-repair item at
  Decide, marked with the act it governs, and charter 14's sorts.

## 2. The triager sorts each red

- **It holds each red** filed with no area (`areas.md`, section 5) and
  hears it on the project's findings topic. It reads the finding's body
  (`red-findings.md`, section 4: the failures, their logs' ends, the
  blame, each culprit goal's title, pull request, `Draft:` path and
  person), and the culprit's words and draft where it needs more, then
  sorts each finding, or each group one act settles (`areas.md`, section
  6): the findings of one culprit where it can be, those with no culprit
  together.
- **Routine,** a bug with a clear repair within what the culprit was
  asked to do, such as a small bug or an assumption that no longer
  holds: it calls `repair` (section 4). Whether that may start with no
  one asked is the act's to judge, by the project's classes (4.1): where
  they decide, the goal starts and its person reads it under Decided
  for you; where they ask, the act refuses, saying to escalate. The
  triager calls no `decided` before it.
- **A product decision, or a bigger issue** the red surfaces, where it
  shows what the culprit's request didn't foresee: two wants at odds, a
  test and the request disagreeing, or a repair that would change what
  a person sees beyond the request.
  - It calls `escalate` (`escalations.md`), `because` `decision`, its
    choices its acts over the findings, the recommended first, and
    `repair` the choice that starts a repair, where one does. Code makes
    the person task, addressed to the culprit goal's person, `Person N`
    in the finding's body, or to the triager's own (`escalations.md`,
    section 3).
  - It carries the answer out with the finding's acts: `repair` with
    `answered` where the answer took the repair choice, its words
    carrying the decision; otherwise `backlog`, `drop` or `hand`, as the
    answer's words say. A repair's own question that needs a
    product decision goes the same way.
- **On a refusal** it does what the refusal's words say (4.2): escalate,
  wait for a repair's end or an escalation's answer, or move the
  blame first. A refused act changes nothing, so a retry after a
  correction is a new act.
- **A flake,** a failure of load or of the machine that failed again
  alone: dropped, saying so. It stays uncleared, so it files nothing
  more until a run passes it (`red-findings.md`, section 7).
- **Blamed wrongly:** moved with `blame` (section 3), then sorted as
  above. The triager reads the finding's current blame, not just its
  filing body. It keeps `owned` or `moved` blame if still right and
  confirms or moves `suspected` blame on evidence before any repair:
  the charter says so; `repair` doesn't refuse it.
- **A culprit still live,** a goal whose changes land straight into
  main, may have its red routed to it (`findings.md`, section 6), as
  news would have reached it; it is judged at its end (section 5).

## 3. Moving blame

- **`blame`,** an act of the `finding` tool and of `temper ctl finding
  blame`, by the finding's holder or a project owner (`areas.md`,
  section 7), on a red finding with a blame (one filed under `wait:
  landed`), uncleared, in any state.
- **To a landing:** a commit that the landing log (`after-landing-storage.md`,
  section 1) holds as a landing of the finding's repository on the
  branch its tier follows. The finding's blame then names that landing
  alone, with its members' goals, milestones and persons as filing
  takes them (`red-findings.md`, section 3). If the log no longer holds
  the commit, the act can name it only when it is the finding's sole
  `owned` or `moved` landing. It then keeps that landing's recorded goals,
  milestones and persons. A tier must still follow a branch, and a
  landing the log holds on another branch is refused.
- **To none:** no landing.
- **Either way** its strength becomes `moved`, and the move's author
  (the acting task or party) and its why, 1 to 200 bytes in a line, are
  kept on the blame. Its title, body, signature, state and holder stay
  as they were: the record's blame is what goal and milestone reads
  count (`../draft/after-landing-repairs.md`, section 6). A later move
  replaces it whole.
- **Refused,** in words: `finding P/N has no blame: it is no red filed
  under landed`; `finding P/N is cleared`; `landing COMMIT is not one
  the landing log holds on BRANCH`; `finding P/N's tier TIER has no
  followed branch`, for a move to a landing when the repository's
  settings today name no branch that tier follows (the branch is read
  from the settings alone, never from past tier runs or the forge; a
  move to none still holds); and as any act is, `finding P/N is not
  yours: its owner is HOLDER`.
- **A many finding** given ids later keeps a moved blame as moved
  (`red-findings.md`, section 5 turns only filed blame suspected).

## 4. Repairs

### 4.1 The act

- **`repair`,** an act of the `finding` tool and of `temper ctl finding
  repair FINDING... TEXT`, by the findings' holder or a project owner:
  one to 16 findings of one project and the triager's words, 1 to
  4,096 bytes; optionally `way`, the name of the way it starts (4.3);
  and optionally `answered`, below.
- **One decision:** the root checks the act (4.2), judging the class
  among its checks, starts the way (4.3) and, in the same decision,
  writes each finding: `routed`, its `goal` the work's root, and its
  repair (section 8): the root, its attempts one more, not cancelled,
  its deadline the root's. Each finding's root hears it as a route's
  news (`findings.md`, section 6). A restart replays the act's answer,
  through the tool call's key or ctl's `--key`, and starts nothing
  twice.
- **Its answer** names the root, whatever the way made: `Repair started
  for findings P/N, P/M: task G.`
- **The class, judged in the act:** for a task's `repair` without
  `answered`, the root judges the project's classes (`.temper/`'s, as
  `decided` takes them, `forge/attention.md`, section 6) for
  kind `findings`, `under` the routine-repair item (below), no paths,
  for the person `decided` would have found for the caller, with their
  dial for the project and the caller's `Asks: always`
  (`forge/attention.md`, section 5). A party's `repair` is its person's
  own act: no class is judged and no row written.
  - *Decided:* the work is started, and in the same decision a
    Decided-for-you row is written for that person, as `decided` writes
    one: its question the words' title line (4.4) and `?`, "Repair 10
    tests that broke when handed-work tracking landed?", or `Start a
    repair for findings P/N, P/M?` for words with no title line;
    its options `Start the repair` and `Ask you`, `took` the first; its
    `why` the line after the title line's empty line, since the title
    is the question, or the words' first line where they have no title
    line, cut on a character to 400 bytes, a carriage return ending it
    dropped, and empty where no line follows; its reach the
    judgement's, and `goal` the work's root. Room for the row is
    checked before anything is made: where the project's rows leave
    none (`forge.decided_per_project`), the act is refused as asked and
    nothing is made.
  - *Asked:* refused, `routine repairs ask in project P: escalate
    findings P/N, P/M`, nothing made and no row written; the triager
    escalates them with `because` `class` (`escalations.md`, section 3).
- **The routine-repair item:** the classes' item of subject `findings`
  whose `act` is `repair` (4.5), so that no
  agent looks its number up. A table with no item so marked judges
  `findings`' own item, as `decided` judges a call naming no `under`:
  its repairs are decided where its owners set starting work on
  findings at Decide, and asked otherwise. Whether repairs run at all
  stays `[landing]`'s `repairs` (section 7).
- **`answered`, a person's answer:** the number of an escalation that
  named a repair choice and whose answer took it (`escalations.md`,
  section 5), made by the caller and holding every finding of the call.
  The class isn't judged, nor `repair_attempts`, the cancel's refusal or
  `repair_goals`, since the person decided: the work counts in no cap,
  its findings' repair marked `answered`. Repairs off, the funds and
  what jig refuses still refuse it, and no row is written. The act
  consumes the escalation in its decision, so a second `answered`
  naming it is refused.
- **Overturned:** a repair's row is overturned as any row is
  (`forge/attention.md`, section 5), and the client's message to the
  triager names the row's root and quotes its question, so a titled
  repair's says what broke: "I overturn your decision. Repair 10 tests
  that broke when handed-work tracking landed? You took Start the
  repair. Cancel task G if it is still live; …". The triager cancels it where it is
  live, and its findings come back as a cancelled task's do (5.3), so
  their next `repair` is refused and the triager escalates them; a root
  already ended has its judging stand.

### 4.2 Refused

Refused, naming why, in these words, checked in this order, a refusal
changing nothing. Each says what the triager does next, as its charter
says (section 9): a class's refusal, `ask before repairing`, and the
funds' are escalated; the cap's waits for a repair's end, which
wakes it; an open escalation's waits for its answer, or for its
withdrawal; `authorizes no repair` carries the escalation's answer out
as its words say; any other is done as its words say. The class's
refusal follows the call's own faults and the attempts', so that it is
never the answer to a call another check would refuse first, and its
place matches the holder's read (`red-findings.md`, section 4, *Read by
its holder*).

- `repairs are off in project P`, where the project's landing has no `repairs`, and
  `repairs are off in project P: tasks.spec_bytes`, where a start found
  the deployment's bound too small (section 7);
- `no triager stands in project P`, where kind 15 resolves to no
  standing task (`areas.md`, section 4);
- `finding P/N is not yours: its owner is HOLDER`, as any act is;
- `finding P/N is not an uncleared red filed under landed`, for a
  finding of another kind, one with no blame, or one cleared;
- `finding P/N is STATE, not new`;
- `findings P/N and P/M are in two repositories`;
- the way's (4.3), in the words a standing role's start meets them
  (`ways/README.md`, 2, and `ways/roles.md`, 1), in their order: for a task, a grant
  that doesn't read, `way` named where the triager has no grant, and a
  way its grant doesn't name; then `project P's ways are not read yet;
  repair again once they are`; then a way not offered, no default, a
  landing exit named and a way that doesn't resolve; then a way whose
  start is neither an agent nor a change, ``way `milestone` starts with
  a gathering; a repair starts a way whose start is an agent or a
  change``, `a person` in place of `a gathering` for a person's start;
- without `answered`: `ask before repairing finding P/N again`, where a
  finding's attempts reached `repair_attempts`, or its last goal was
  cancelled;
- `finding P/N is in escalation E, still open`, where an escalation
  holds it (`escalations.md`, section 4);
- with `answered` E: `escalation E authorizes no repair of finding
  P/N`, where E is no escalation the caller made that is answered with
  its repair choice and holds the finding, or was consumed;
- without `answered`, by a task: `routine repairs ask in project P:
  escalate findings P/N, P/M`, where the class asks or its row has no
  room (4.1);
- without `answered`: `project P has its K repairs live: task G, task
  H`, where `repair_goals` are live (section 6);
- `the triager's period has L left, short of the repair's budget B`,
  B its budget (4.3), L what its numbers leave (budget less spent, spent below and
  reserved), since money waits for its person (`agent/standing.md`,
  section 5);
- a making jig refuses (a model, the delegation's room or depth), in
  its refusal's words.

### 4.3 The work

- **Its way** (`../draft/ways-only.md`, 5.5): the act's `way`, else the
  triager's default, the first way its grant names that the project
  offers and that isn't a landing exit, or with no grant the project's
  default (`ways/README.md`, 2, and `ways/roles.md`, 1). The ways offered are the
  project's, or the stock's where its revision holds no `ways.toml` or
  it has no home, so a repair always starts a way, in any project. The
  triager's grant bounds a task's act alone: a party's act may name any
  way the project offers, the work still the triager's.
- **Resolved as a start resolves it** (`ways/README.md`, 4), at the
  project's newest revision, the triager's person its person requester.
  Its start is an agent or a change: a gathering, which jig admits only
  as a party's root, and a person, whom an escalation asks instead
  (`escalations.md`), are refused (4.2). Its inputs: the findings'
  repository as `repository`, where the start takes one (a change, or an
  agent holding a branch, as `ways/README.md`, 2 refuses it elsewhere);
  4.4's words; no values of its own, so its charter, models, priority,
  tracking, closer, branch and gates are the way's through the layers
  (`ways/values.md`, 1). The stock `goal` makes an agent holding its own
  branch that lands whole (`forge/branches-closer.md`, section 1); the
  stock `change`, one change into the repository's landing branch.
- **Its budget:** the way's where the layers give one, refused where
  the triager's period leaves less (4.2), never cut; else as the
  triager's own call starting it takes one: half of what the period
  leaves for an agent (`agent/tools-goal.md`, 1), a change's spend for
  a change (`agent/tools-change.md`, 1).
- **The triager's delegate,** whoever acted: made by the root for the
  standing triager, funded from its period's budget (`Funder::Task`),
  its authority the triager's narrowed as a role's start narrows it, one
  level shallower, its contract the start recipe's. Its questions and
  result reach the triager as its own delegate's; each result wakes it,
  and it starts what waits.
- **A work of its own beneath the triager:** it carries the way's
  recipes and is made from the start recipe, the root of a work started
  beneath the triager (jig's `domain/tasks/recipes.md`, 3), so whatever
  it starts follows the way's edges.
- **Made as jig makes an application's goal for a task** (jig's
  `domain/authority.md`, 6.3): a number allocated as a follow's task
  is, then the seed's making with the recipes, checked first
  (`Core::check_make`), in the decision that takes the act.
- **Its deadline** is `repair_deadline` after its making, kept on its
  findings' repair. The forge wakes at it (as it wakes for a change's
  wait, `next_wall_deadline`) and asks the root to end the work's root failed,
  once, through jig's failing by the application (jig's
  `domain/tasks/lifecycle.md`, section 13), its reason `past its repair
  deadline of H hours`. jig's own deadline is not set on it, so jig
  never holds it for one.

### 4.4 Its words

Within `tasks.spec_bytes`, in this order:

```
TITLE

WORDS

Repository: REPOSITORY. Tier: TIER.
Name each finding a change repairs in its pull request's body, by its line:
Fixes-finding: N
Fixes-finding: M

Finding P/N: TITLE
Attempt A of R.
Still failing after task G: K of its tests.
ID
BODY
```

- **TITLE,** the act's words' own title line where they open with one,
  and otherwise the code's, `Repair K tests failing in TIER`.
- **The words' title line:** the act's words open with one where their
  first line, up to the first line feed and without a carriage return
  ending it, holds 1 to 60 characters and the line after it is empty,
  or a carriage return alone:
  "Repair 10 tests that broke when handed-work tracking landed", an
  empty line, then the sort. The triager writes it, saying in plain
  words what broke and since what (section 9); code takes the line as
  it stands and judges none of its words. A first line past 60
  characters, or one with no empty line after it, is no title line:
  the words go whole under the code's title, as from a caller that
  writes none. A goal or a row already made keeps its words.
- **TIER,** in the code's title and the repository's line, the
  findings' distinct tiers, oldest finding's first, joined by `, `: one
  repository's findings may be of several tiers (4.2 refuses only two
  repositories).
- **The code's title,** at most 60 characters: K the distinct ids of
  the findings (`1 test`; `many tests` where a finding's signature
  says `many`); where the line would pass 60, TIER is cut and ends with
  `…`; the repository's line and each finding are never cut for it.
- **WORDS,** the act's, whole but for a title line and its empty line,
  which TITLE took: the triager's sort and, where a person decided, the
  answer. Where nothing follows the title line's empty line, WORDS and
  the empty line after them are left out.
- **Each finding,** oldest first: its number and title, its attempt
  (this repair's, of `repair_attempts`), where it was tried before the
  task before and the tests still failing then, one id a line, then its
  body.
- **Cut** to the bound from the last finding back, whole findings
  dropped, then `and more: finding P/N, finding P/M` naming the rest;
  the lines before the findings are never cut, since the act's words
  and 16 `Fixes-finding` lines fit within the bound (repairs are off
  where `tasks.spec_bytes` is below 8,192, section 7).

### 4.5 The classes' item and the row

What 4.1 adds to the classes and to Decided for you
(`forge/attention.md`, sections 5 and 6), kept here while that document
is at its size's mark:

- **An item's `act`:** the classes' `Item` gains `act`, none or the act
  whose own judgement takes the item as its `under`: `Act::Repair`,
  `repair`, of subject `findings` alone. `Classes::acting(act)` gives
  its item's number, or 0 with none. `Classes::check` refuses, naming
  the item as for its other faults, an `act` on an item of another
  subject than its act's, and a second item of one act. The project's
  classes keep every item's `act` (`forge/attention.md`, section 6).
  `act` is an added field of the store's and the client wire's
  `ClassItem`, none in an item from before, and a settings file's item
  member `"act": "repair"`, absent for none.
- **A row an act writes:** an act that judges the classes in its own
  decision writes the row `decided` would, by the same rules of room
  and erasing: `repair`'s decided row (4.1) and `escalate`'s asked row
  (`escalations.md`, section 3), their question, options and why the
  act's. A Decided-for-you row gains `goal`, none but for a row an act
  writes with the goal it made: an added field of the stored row, the
  document's row and the client wire's, none in a row from before. The
  client's row names it.
- **Overturning a row with a goal:** the client's message to the task
  ends `Cancel task G if it is still live; its findings come back to
  you, and their next repair asks me.` in place of asking again, within
  the message's 512 bytes as the question is cut.

## 5. Judged at its end

### 5.1 What is judged

- **Any task a red is routed to,** a repair's root, a goal or a change,
  by `repair`, by `route` (the
  culprit's live goal included), by a goal started on a person's
  answer, or as its red is filed under `wait: cleared`
  (`red-findings.md`, 2): at its end, each uncleared blamed red finding
  (`red-findings.md`, 3), whichever wait filed it, that is `routed` to
  it is judged. A
  finding routed by `route` or by its filing gains a
  repair record then, its attempts 0, so a routed goal counts in no
  cap.
- **The root hears every task's end** (jig's `Ask::Release`, with its
  ending), and asks the forge to judge where a finding is routed to it.
  A finding of any other kind still routed to the task is judged then
  by `finding-acceptance.md`, 7.

### 5.2 By which run

- **Ended done or failed, having landed:** its last landing is the
  newest the landing log holds of the findings' repository whose members
  name the task: as their goal, or as the change itself where the task
  is a change, as the stock `change` way's root is. It is judged by the first judged run of the tier whose
  range holds that landing, as the log's verdict of that tier on it
  marks it. Where that tier already judged it, at once, by the tier's
  last judged run.
- **Ended without landing:** at once, by the tier's last judged run,
  since nothing it did reached the branch.
- **Its landing not held,** the log having let it go, or on another
  branch than the tier's: by the tier's first enumerated judged run
  that starts after the goal's end.
- **Told apart by a kept change:** the log alone can't tell a landing
  it let go from none. A goal with no landing in the log is judged as
  one whose landing the log let go when the forge still keeps a change
  of it landed, and as ended without landing when it keeps none.
- **A many run judges nothing:** a finding waiting on a landing that a
  many run covers, or judged at once while the tier's last run was
  many, waits for the tier's next enumerated judged run.
- **A held tier judges at its release,** by its last judged run then; a
  tier that has judged no run waits for its first.
- **Kept on the finding's repair** while it waits (section 8):
  `Landing(commit)`, `After(run)` or `Release`.

### 5.3 What it finds

- **Cleared:** a finding none of whose ids the run failed again is
  cleared by it, as `red-findings.md`, section 6 clears one, at any
  state. A run that judges a waiting finding has cleared it first where
  it can, so only those still failing are left.
- **Back to its holder:** each finding the run still fails goes back
  `new`, its goal none, its holder's again by the rule (`areas.md`,
  section 4), with its tests still failing on its repair and why kept as
  a hand-off's is, its hander none: `repair task G ended and TIER run M
  still fails K of its tests` (`task G ended…` for a task `repair`
  didn't start; `TIER's last run` where the tier's record keeps no run
  number, one from before it kept one). Its holder hears it as a
  hand-off (`areas.md`, section 5), the news's third line `Back: WHY`.
- **Cancelled:** a cancelled task's findings go back at once, the same
  way, with why `repair task G was cancelled` (`task G was cancelled`),
  and their repair marks the cancel.

## 6. Then a person, and the cap

- **Then a person:** where the classes ask, past `repair_attempts`, or
  after a cancel, `repair` refuses the finding (4.2). The triager then
  escalates it (`escalations.md`), or backlogs or drops it. A repair the
  answer chose is `repair` with `answered` (4.1): started as any
  repair, judged at its end as one, and counting in no cap.
- **The cap:** a repair's root is live from its making to its end; the
  live ones are the distinct roots the project's findings' repairs name
  with a deadline kept and not `answered`, at most `repair_goals`. The
  forge clears a root's deadline from its findings at its end.

## 7. `[landing]`'s `repairs`

- **A member of the project's landing** (`landing-settings.md`, 1.1),
  `[landing]`'s in its home's `.temper/landing.toml`
  (`../protocol/landing-file.md`, 4), none by default and in the stock,
  taken as the landing's others are (`landing-settings.md`, 1.5):

  | Member | Default | Bounds |
  |---|---|---|
  | `repair_goals` | 2 | 1 to 16 |
  | `repair_attempts` | 2 | 1 to 8 |
  | `repair_deadline_ms` | 86,400,000 (24 hours) | one hour to 7 days |

  What a repair starts, and its charter, models, priority and budget,
  are its way's (4.3): `goal`, the shape of a repair goal the member
  held before ways, is retired (`../draft/ways-only.md`, 5.5).
- **In `.temper/landing.toml`** as `[landing]`'s other members, an
  inline table, `repairs = { repair_goals = 2 }` beside `wait =
  "landed"`, absent members at their defaults, so `repairs = {}` is on
  at every default (`../protocol/landing-file.md`, 4). A `goal` member
  is an unknown key.
- **Judged in the file** (`../protocol/landing-file.md`, 5): a fault
  without `wait = "landed"` (`repairs: needs wait landed`), and a
  member out of bounds.
- **Checked at each start:** `tasks.spec_bytes` below 8,192 turns the
  project's repairs off until a start finds it whole. The start
  goes on: it refuses nothing for it. Its report is `repair`'s
  refusal, naming the project and the field (4.2), since a start has
  no report of its own for a setting it can't honour. The root checks
  it as the engine opens, at its first revision (`route/kinds.rs`),
  and the forge holds which projects are off, in memory, until the
  next start. A way that no longer resolves turns nothing off: the
  repair naming it is refused (4.2).
- **Findings on:** the draft also refuses `repairs` without findings
  on; `[landing]`'s `findings` member isn't built (`landing-settings.md`,
  1.1), so the check waits for that member.

## 8. The store and the wires

- **`Finding`** (`findings.md`, section 2) gains `repair`, a
  `FindingRepair`, none until a goal is routed it; `FindingBlame`
  gains `moved`, a `BlameMove`, and `BlameStrength` the variant
  `Moved`. Each is an added field of the registered `temper-store`
  family with its default (none), so no version moves and no patch
  comes (`../protocol/store.md`, section 2, and `../protocol/store-versions.md`, section 1); a finding filed
  before reads as unrepaired and unmoved. The store's `ProjectLanding`,
  kind 4's record, drops `repairs` by its tombstone with every other
  field, read by no one (`../protocol/configuration/settings-kinds.md`, 1).
- **In the code,** the forge's vocabulary
  (`temper-engine-domain-forge-vocabulary`) holds:
  - `FindingRepair { goal: u64, made: bool, attempts: u8, cancelled:
    bool, failing: Box<[Box<[u8]>]>, until: Option<Wall>, judging:
    Option<RepairJudging> }`: the last goal routed it, whether `repair`
    made it, the goals `repair` made for it, whether its last goal was
    cancelled, its ids still failing at its last judging (at most the
    signature's 64), a live repair goal's deadline, and what its judging
    waits for;
  - `RepairJudging { Landing(Commit), After(u64), Release }`;
  - `BlameMove { by: Filer, why: Box<[u8]> }` and `FindingBlame`'s
    `moved: Option<BlameMove>`;
  - the setting as written: `RepairSettings { goals: u8, attempts: u8,
    deadline_ms: u64 }` and `ProjectLanding`'s `repairs:
    Option<RepairSettings>`, as `.temper/landing.toml`'s reader gives it
    (`../protocol/landing-file.md`, 6);
  - the setting resolved at a start and at each revision of the home
    (section 7): `Repairs { goals: u8,
    attempts: u8, deadline_ms: u64 }`, in the forge's memory
    only, which `Domain::project_repairs(project) -> Result<&Repairs,
    Box<[u8]>>` answers, its `Err` 4.2's first refusal's words;
  - `Triage`'s variants `Repair(RepairAct)` and `Blame(BlameAct)`,
    `RepairAct { more: Box<[u32]>, words: Box<[u8]>, way:
    Option<Box<[u8]>> }` (the findings
    past `TriageFinding`'s `number`, and the way named, 1 to 32 bytes) and `BlameAct { landing:
    Option<Commit>, why: Box<[u8]> }`; `FindingDone`'s `Repaired(u64)`
    and `Blamed`, and `TriageFindingAnswer`'s `Repaired(u64)`, the goal
    a repair made, beside `Triaged`. New refusals are
    `FindingRefusal::Words` in 4.2's and section 3's words. The stored
    finding reply (`FindingResult`) appends `repaired` and `blamed`.
    `FindingReply` appends `more: Box<[u32]>` (at most 15) and
    `landing: Option<Commit>`, in the store defaulted empty and none:
    the call's `RepairAct.more` and `BlameAct.landing`, set for
    `repair` and `blame` whatever the result and empty and none for
    every other act, so that the tool's answer is worded from its reply
    alone, on a restart too.
- **For a person's answer and the class** (4.1): `FindingRepair`
  gains `answered: bool`, whether `repair` made its goal with
  `answered`, an added field, false in a repair from before; `RepairAct`
  gains `answered: Option<u64>`, which no answer's words need, so the
  stored reply keeps none of it, nor of `way`. The
  Decided-for-you row's `goal` is `forge/attention.md`, section 5's. The
  holder's read of a finding carries the lines of `red-findings.md`,
  section 4, *Read by its holder*, as words, stored nowhere.
- **The tier's record** (`temper-engine-domain-forge-tiers`' `Record`)
  keeps its last judged run's number where it keeps none today, an
  added field, none in a record from before, for judging's why (5.3).
- **The finding tool** (`agent/tools.md`): its `act` gains `repair`
  and `blame`, and its members `numbers` (an array of 1 to 16 finding
  numbers, for `repair`), `words` (for `repair`) and `commit` (40 or 64
  hex digits, for `blame`, absent for none; `why` as `hand` takes it).
  The enumeration's growth moves the host tools' contract to its next
  version, as `findings` moved `decided`'s, the previous version's
  adapter handing its `finding` calls on unchanged. `answered`, an
  escalation's number, for `repair`, came with `escalate`
  (`escalations.md`, section 6). `way`, a string of 1 to 32 bytes, for
  `repair`, moves the host tools' contract to its next version
  (`../protocol/wires.md`, 7), the version before's `finding` calls
  handed on with no way.
- **Retired with `goal`** (section 7): `RepairGoalSettings`, `NamedLlm`,
  `NamedLater` and `NamedModel`, which nothing else reads, leave the
  code and the store's and the client wire's texts with no tombstone:
  a record takes none (`skein/docs/design/data/codec/README.md`, 3),
  and no layout dev.fabrig.ai runs holds kind 4's `repairs`
  (`temper/tests/codecs/deployed/`), so no plan toward one needs it. A
  value written with `goal` reads at the layout after, `goal` skipped.
- **ctl** (`../client/ctl/tools.md`): `finding repair FINDING...
  TEXT [--way NAME] [--answered E] --key KEY` (`../client/ctl/findings.md`, section
  5) and `finding blame FINDING (--landing COMMIT |
  --none) TEXT --key KEY`, FINDING as `P/N`, all of one project, COMMIT
  40 or 64 hex digits, TEXT the act's words or the blame's why, NAME the
  way. They
  send `TriageFinding` with the act, the wire's repair gaining `way`, an
  added field, and print `repair started for
  P/N, P/M: task G`, or `blamed: P/N on landing COMMIT` (its first twelve
  digits) or `blamed: P/N on no landing`; a refusal prints its words,
  exit 2.
- **The client's wire** (`../client/forge/records.md`): `Triage` gains
  `repair` and `blame`, and the triage answer the root a repair started,
  in its next layout, unbridged (`../protocol/wires.md`, section 9).
- **The worker** sees a repair's work as any work.

## 9. The stock

- **The stock classes:** `Classes::stock` (`temper-protocol-reaches`) has an eighth item after
  `findings` at Ask: kind `findings`, at Decide, its words "routine
  repairs after landing", the rule as its person reads it under
  Decided for you ("Allowed: routine repairs after landing.",
  `../client/pages/home-decisions.md`, 1, *What allowed it*), its `act`
  `repair` (`forge/attention.md`, section 6). So a routine `repair` is
  decided, and any other `findings` choice still asks. A project whose
  `.temper/ways.toml` writes no `[defaults.reaches]` takes the item's
  `act` and words; one that writes a table of its own keeps it as
  written, judged as 4.1 says.
- **Charter 14's instructions**
  (`../../../crates/temper-engine-service-stock/src/stock/triager.md`)
  say section 2's sorts in few words, one a finding or a group: a
  routine red, a bug with a clear repair within what the culprit was
  asked to do, calls `repair`; a product decision, or a bigger issue
  the red surfaces, calls `escalate`; a flake is dropped; wrong blame
  is moved first. They carry an answer out with `repair` and
  `answered`, `backlog`, `drop` or `hand`; on a refusal, do what its
  words say; on an overturned repair, cancel its task where it is live.
  They call no `decided` before a repair and build no person task by
  hand. A repair starts their default way, the first their grant names;
  they name `way` for another way their grant names where its words fit
  the repair better. A routine `repair`'s words, and an answered one's, open with a
  title line (4.4) saying in plain words what broke and since what,
  the culprit goal read from the red's blame: "Repair 10 tests that
  broke when handed-work tracking landed". What a person reads, the
  questions, contexts and choices of `escalate` and `decided` among
  it, they write for someone who knows software but not the project's
  code (`areas.md`, section 6, *Its groups*). A project that wants
  other sorts writes its own words for the triager.

## 10. The world

Focused, each failing first, in the forge domain's library tests and
the root's world (`temper-engine-domain-world`):

- settings: `[landing]`'s `repairs` reads from `.temper/landing.toml`
  with its defaults; is a fault without `wait = "landed"`, and with a
  `goal` member as unknown; a start with `tasks.spec_bytes` below 8,192
  turns repairs off;
- repair: a party's `repair` in a project with no `.temper/` naming
  `goal`, and a triager granted `goal` first naming none, each start the stock `goal`
  for two findings: an agent holding its own branch, carrying the way's
  recipes beneath the triager, its title line within 60 characters, its
  words naming each finding by `Fixes-finding: n`, each finding routed
  to it with attempt 1; a triager with no grant there starts the stock
  `change`, a change into the findings' repository; a project's own way
  named; words opening with a title line give the root that title, the
  rest of the words below it; words with none, or with a first line
  past 60 characters, keep the code's title and the words whole;
  refused at `repair_goals` live, past `repair_attempts`, after a
  cancel, across two repositories, with `repairs` off, and by each of
  the way's refusals in 4.2's words, a gathering's and a way outside
  the grant's among them; a restart mid-decision starts the work once;
- judging: a repair's root that landed, a goal and a change, whose run
  still fails its tests, sends its finding back `new` with its why; one
  ended without landing is judged at once; a cancelled one's findings go
  back at once; a root past `repair_deadline` ends failed and is judged;
  a finding routed by `route` is judged at its goal's end;
- blame: `blame` moves a finding's blame to another landing or to
  none, its strength `moved`, its mover and why kept; after the log
  drops a commit, confirming its `owned` or `moved` attribution keeps
  the finding's recorded goals, but suspected or changed attribution
  to a dropped commit is refused;
- the class: on the stock table, the triager's `repair` starts its work
  and writes its Decided-for-you row naming the root, with no `decided`
  called, its question the words' title line and `?` and its `why` the
  line after the title's empty line, or with no title line the code's
  question and the words' first line, and Overturn's message quoting
  that question; on a table whose routine-repair item asks, or with `Asks:
  always`, or with no room for the row, it is refused saying to
  escalate, nothing made; a party's `repair` judges nothing;
- answered: `repair` with `answered` of an escalation whose answer took
  the repair choice starts the work past `repair_attempts` and the cap,
  counted in no cap, and consumes it; a second, one of another task's
  escalation, and one naming a finding it doesn't hold are refused;
- stock: the classes hold the
  routine-repair item at Decide with its `act` and its words, and
  charter 14 names the sorts, `repair` and `escalate`, a repair's title
  line, its `way`, and words a person reads written for someone who knows
  software but not the code, within its room.

Fuzzy: random runs, landings, task ends, restarts, triage acts and
blame moves keep every failing id in at most one uncleared red finding
of its tier, live repairs within `repair_goals`, and each
finding's attempts within `repair_attempts`.

## 11. Later

- **The draft's Later** (`../draft/after-landing-repairs.md`, section
  12): repairs in the culprit's milestone, a revert as a red's option,
  a repair goal's own tier run.
- **Findings on:** `repairs` refused without `[landing]`'s `findings` on,
  once that member is built.
- **Pages:** repair and blame acts on the findings page; until then,
  ctl and the agents' tool.
