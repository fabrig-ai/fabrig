# The forge's records

`temper-client-protocol-wire`, generated from one schema (jig's
`protocol/client/wire.md`, section 1, and `jig/docs/design/protocol/client/README.md`, section 8):

## 1. The family
- **`FORGE`:** the forge connector's number, 1, which is the family's
  owner number on the wire, under which its records travel as bytes
  (jig's `protocol/client/README.md`, section 8), and the engine's one
  configured connector (`engine.connectors`,
  `../../protocol/configuration/README.md`, section 2).
- **`Owner`:** temper's owners, one enum the engine's root and the
  client root share, with the functions from an owner to its number and
  back (jig's `client/domain/root.md`, section 15): `Forge`, `FORGE`'s
  number; `Pages`, temper's pages, 2; and `Runner`, the agents' tools'
  runner (`../ctl/README.md`, section 4), 3: numbers no connector takes, never
  reused. `Pages` and `Runner` ask only for jig's operations, reads and
  subjects, so no request, read or subject of their own reaches the
  engine.
- **`CLIENT_VERSION`:** the version of every record below, the number
  the schema's `family` line names. It moves with the family's layout,
  at the landing that changes it: a request, an outcome, a read, a
  subject or a field added to the family (the FORGE requests of
  `../engine.md`, the picker's ids in `Adopt`, a change's panel) changes
  its schema and generated records, and moves its
  version by one, its layouts' list taking the new version's line;
  `PUBLIC_VERSION` does the same for the visitors' records (jig's
  `protocol/client/versions.md`, section 1).
  The engine serves exactly one version (jig's `protocol/client/versions.md`, section 1): a client of another
  is out of date for the forge (`family.md`, 4), and its kept adoption is dropped
  as kept work at start (`../line.md`, 6; jig's `protocol/client/small-store.md`, section 1).
## 4. A change’s panel
- **A change's panel, the subject `change`** (`served.md`, 2): of a
  project's scope, its window unused, naming the change task's number
  (u64). On the wire it is `Watching`'s `change`, `Watching` naming
  which of the family's subjects a watch is, as `Reading` names a read.
  Its document, `ChangePanel`:
  - the task (u64); the repository's forge's number (u16), its owner
    and name; the change's branch and its landing branch (byte strings,
    each bounded as `Adopt`'s); its head: none before its branch is
    pushed, or a commit (32 bytes, as the forge connector keeps one);
  - its pull request: none yet, or its number (u64) and its address on
    the forge (a byte string of at most 2048 bytes, empty for a forge
    with no address: GitHub's `web`, Forgejo's `git` base, none for a
    fake, `served.md`, 2);
  - its step: taking, appended after the step's last variant, while a
    change opened from a pushed branch takes it
    (`../../domain/forge/change/opened.md`, 4); producing, opening,
    recreating, reopening, checking, gating, queued (its place, from 1 (u32), and the tasks ahead of it,
    nearest first, at most 64 (u64 each)), first, updating, resolving,
    repairing (its reason: CI, including a failed landing test gate,
    a gate by its number (u64), a semantic
    conflict, or a person's request for changes on the forge,
    `../../domain/forge/change/gates.md`, 1), landing, or landed (its merge commit, 32 bytes); verifying,
    red and cleared also carry the merge and at most 32 tier strings of at
    most 8192 bytes each. A tier string names its run and every full failing
    ID owned by or suspected of that landing, or explicitly `many tests`.
    The bound holds the 16 admitted IDs of up to 256 bytes each, their
    separators and tier/run words; IDs are never cut to fit the wire;
  - its hold: none, or why: stalled; past its repairs, its resolutions
    or its updates; its branch moved; its branch missing; its pull
    request closed; its pull request retargeted; a delegate or effect
    failed; a person rejected a gate; CI's runner kept failing; a red
    stands after a repair that changed nothing; the close check refused
    the branch; its copy is responsible for a repair; or the landing
    base gained `.goal/`. A held change's step is the one it was held at;
  - its wait: none, or why it waits, `ChangeWait`: for room in the
    forge's outbox, `outbox_room` (`../../domain/forge/room.md`, 7);
  - the task its step runs: none, or its number (u64);
  - CI at its head: unknown, pending, passed or failed;
  - its gates, at most 64, each with its number (u64), its kind (review,
    approval or check), whether it blocks (bool), and its verdict at the
    head: none, pending, approved, or changes asked;
  - its repairs, its resolutions and its updates, each used of its
    limit (u32 each);
  - its questions (`../../domain/forge/change/questions.md`, 1): its route, none
    or up; the questions taken, used of its limit (u32 each); and its
    open questions, at most 8 in the order taken, each with its asker's
    task (u64) and the question's number there (u32), the first line of
    its words (at most 256 bytes, cut on a UTF-8 boundary and marked),
    and where it stands: taken, asked
    of the change's requester, or answered and held, with its blocker,
    a dependency's task (u64) or message room, and since when, an
    instant, each none where the change's record keeps none
    (`../../domain/forge/change/notices.md`, 2): a field of the held
    variant, so the family's version moves. A change past its bound
    shows the question that held it among them, as its hold says;
  - its source (`../../domain/forge/change/opened.md`, 6), `source`,
    appended after the record's last field: none for a change with no
    source, or `PanelSource`: the source `branch` (bytes, bounded as
    `Adopt`'s), the `at` named (an option of a commit, 32 bytes) and the
    `kept` head (an option of a commit, none before taking selects it);
  - its sign-offs, `signed`, appended after `source`, `= []`: at most
    8, each a `ChangesSigned` (9), its `name` none. Once the change's
    merge was admitted, the sign-offs kept with it, in their order
    (`../../domain/forge/change/gates.md`, 2, *Sign-offs kept at
    landing*); before that, the owners' sign-off of `.temper/` given in
    temper at its current head, where one stands
    (`../../domain/forge/temper-dir.md`, 5.3, `owner_signed`), and none
    else. Before admission a rule's approval on the forge shows as its
    counted line in `approvals` instead, and an owner's on the forge
    for `.temper/` among the sign-offs once the merge keeps it.
## 6. A person’s state
- **A person's dial, the subject `dial`:** of the party's own scope,
  with no fields, its window unused; on the wire `Watching`'s `dial`, in
  the place Away's `away` held, one subject for the deployment and each
  watcher's own rows, as `dismissed` (below). Its document, `Dials`:
  `rows`, at most 1,024, each `DialRow { project, position }`, `position`
  a `ReachDial` (`../../domain/forge/attention.md`, 4 and 6), in key
  order; a project with no row is `as_set`. *The client watches it*
  while How work runs is open (`../pages/settings-workflow.md`, 1), as
  it watches `devices` while Telling you is, a watch refused or ended
  with no rows: then the dial's choices are not drawn. `temper ctl dial
  show` reads it (`../ctl/tools-reads.md`, 1).
- **A person's devices, the subject `devices`:** of the party's own
  scope, with no fields, its window unused; on the wire `Watching`'s
  `devices`, after its last variant, one subject for the deployment and
  each watcher's own rows, as `dial`. Its document, `Devices`
  (`../../domain/forge/being-told.md`, 1): `rows`, at most 8, each
  `DeviceRow { number, label, at, endpoint }`, in number order. *The
  client watches it* while Telling you is open (`../pages/told.md`), and
  `temper ctl push list` reads it (`../ctl/tools-reads.md`, 1).
- **What was decided for a person, the subject `decided`:** of the project's
  scope, on the wire `Watching`'s `decided`, `DecidedSubject { project }`, its
  window unused. Its document, `Decisions` (`../../domain/forge/attention.md`, 5):
  `project`; `rows`, at most 128, each `Decision { number, task, at, question,
  took, why, overturned, reach }`, `took` the option's words; `asked`, at most
  128, each `Asked { number, task, at, reach }`, a call that was answered ask;
  each list the asking party's alone, newest last; and `cut`, whether either
  left older rows out. `reach` is a `Reach` (`../../protocol/configuration/settings-kinds.md`,
  1): the kind, the class, the reason, the item used, the sets touched, the
  patterns matched, the used item's words and the dial's position. *The client watches it* per
  project while a page that shows it is open, at most `DECIDED_PROJECTS`, 4,
  at once (`../pages/home-decisions.md`, 1), and decodes each reach by the kit's
  `reach_from`.

  *Each row's task* (`../../draft/steady-pages.md`, section 5): `Decision`
  ends with `facts`, an option `= none` of `DecidedTask { title: bytes
  256, milestone: option ChangeFrom, ended: option DecidedEnd }`, and
  `DecidedEnd { at: u64, done: bool }`: the row's task's chip title, cut
  at a character's boundary; the milestone it comes from by its lineage,
  as a need part's `milestone` is found (`parts.md`, 3, `NeedPart`), over
  live and ended tasks alike; and its ending, none while it is live, else
  its `ended_at` and whether it ended done. `facts` is none where the
  engine has not made them: their load under way or failed, or the task
  not of the project. The engine's root joins them to the forge's
  document as it joins the changes' provenance (9, *Where each row came
  from*): from the core's live tasks, else the ended rows loaded as an
  ended task read loads them, kept memory-only by task, bounded, the
  least recently used dropped first, the subject marked when a load
  arrives. The subject is marked too where a row's task ends, and where
  it or its milestone has its words amended. The client reads no task for
  a row (`../pages/home-decisions.md`, 1). The fields change the client
  wire's layout, its version frozen (`../../protocol/wires.md`, 9).
  *A chat's answers and suggestions*
  (`../../domain/copies/following.md`, 4, 5 and 7): `Decision` and
  `Asked` each end with `answered`, an option `= none` of `Answered {
  asker: u64, question: u64, head: option bytes 64 }`, and `Asked` then
  with `suggestion`, an option `= none` of `Suggestion { options: list 6
  bytes 120, took: u8, why: bytes 400 }`.
  *The goal it started* (`../pages/home-decisions.md`, 1, *On Home*):
  `Decision` then ends with `goal_title`, an option `= none` of bytes 256,
  the chip title of the goal the row's `goal` names
  (`../../domain/red-repairs.md`, 4.5), cut at a character's boundary. The
  engine's root joins it as it joins `facts`, from the core's live tasks,
  else the ended rows loaded, the subject marked when the goal's load
  arrives and where the goal has its words amended; it is none where `goal`
  is, and where the engine has not made it. Nothing is stored for it, and
  the client reads no task for it. The field changes the client wire's
  layout alone, its version frozen, so a page of the older layout reloads
  (`../../protocol/wires.md`, 9).
- **A chat attended, `Attend { chat: u64, leave: bool = false }`:** a
  request of the forge family, answered `Attended` or refused unknown
  (`../../domain/copies/following.md`, 6); the chat's copy record ends
  with `attended: bool = false`.
- **A person's standing offers, the subject `offers`:** of the party's
  own scope, with no fields, its window unused, on the wire `Watching`'s
  `offers`, after its last variant, one subject for the deployment and
  each watcher's own rows, as `dismissed`. Its document, `Offers`
  (`../../domain/copies/following.md`, 7): `rows`, at most 64, each
  `StandingOffer { chat, number, way, title, prompt, attended }`, newest
  last, and `cut`. `temper ctl offer list` reads it
  (`../ctl/tools-reads.md`, 1).
- **A person's chats, the read and the subject `chats`:** on the wire
  `Reading`'s `chats`, `ChatsRead { project: option u32 }`, and
  `Watching`'s `chats`, `ChatsSubject { project: option u32 }`, each
  after its last variant, its window unused. None reads across the
  reader's projects under the party's own scope, a project under that
  project's, whatever scope the request names; one subject number for
  the deployment and each watcher's own rows, as `offers`. Its
  document, `Chats` (`../../domain/copies/following.md`, 7): `rows`,
  at most 32, each `ChatRow { chat: u64, project: u32, title: text 240,
  last_activity: u64, state: CopyState, change: option CopyChange,
  started: list 16 CopyStarted, cut: bool }`, newest activity first,
  and `cut`. `CopyStarted` ends with `title`, text 240 `= ""`, its
  root's title, on the copy read too. They change the client wire's
  layout alone, its version frozen (`../../protocol/wires.md`, 9).
## 7. Findings
- **A project's findings, the subject `findings`:** of the project's
  scope, for a party with a role there; on the wire `Watching`'s
  `findings`, `FindingsSubject { project, filter }`, `filter` a
  `FindingsFilter`: `triage`, `FindingsTriage { state, mine }`, `state`
  an option of `new`, `routed`, `backlog` or `dropped`, `mine` whether
  only the reader's (`../../domain/areas.md`, section 5); or `goal`, a
  `FindingsGoal { goal }`, or `milestone`, a `FindingsMilestone {
  milestone }`, a u64 each, the findings whose blame names that goal or a
  goal of that milestone, in every state
  (`../../domain/red-findings.md`, section 10). An enum's case carries a
  record, as `HolderTask` does, hence the two of one field. The root makes its
  document, since holders read the core (`../../domain/areas.md`,
  section 4). Its document, `Findings`: `project`; `rows`, at most 128,
  newest first, each `FindingRow { number, kind, severity, area, state,
  title, holder, at, why, hander, goal, reason, cleared, no_longer_run,
  delivery }`, `holder` a
  `Holder`, `at` when it was
  filed, `why` the last hand-off's, option, and `hander` who made that
  hand-off, a task or a party as `filer` is, option, present with `why`
  (`../../domain/findings.md`, 2; `../pages/needs-you.md`, 1); `goal`,
  option, the task it was routed to; `reason`, option, a drop's, text
  of 400; `cleared`, option, a `FindingClearing { tier, run, at }`, the
  tier, its signature's source, bytes of 64, the run that cleared it
  and when (`../../domain/red-findings.md`, section 6); `no_longer_run`,
  option, bytes of 64, `none` when absent: an uncleared finding's tier,
  its signature's source, where that tier is no longer among its
  repository's tiers in force (`../../domain/after-landing-runs.md`,
  section 1), derived as the document is made; `delivery`, option, an
  added member, `none` by default and where no task holds the finding,
  a `FindingDelivery`: `unknown`, a finding an earlier build filed, open
  and a task's, or `held`, a `FindingHeld { task, generation, since,
  state, raised }`, `state` one of `delivered`, `blocked`, `heard {
  attempt, at }`, `deferred { until, words }` and `settled`, `raised` a
  bool (`../../domain/finding-holdings.md`, 4 and 9). With `mine`, a
  party holding role 0 of the project also gets each finding whose
  delivery is `held` and `raised`, as its card (`../pages/needs-you.md`,
  1, *Why it reached you*); `areas`, at most 16, the
  project's areas in their order (`../../domain/areas.md`, section 2),
  each `AreaRow { name, words, owner, holder }`, `owner` an option of
  `AreaOwner` (`../../protocol/configuration/settings-kinds.md`, 1),
  none for an area the home's `.temper/areas.toml` holds and kind 14
  owns none of, and `holder` an option of `Holder`, none where its owner
  does not stand or it has none; `areas_from`, option, a `FileRevision`,
  the home's revision whose `.temper/areas.toml` gives the areas, none
  where they are kind 14's; `triager`, its owner, option, and its
  holder; and `cut`, whether rows were left out. Marked at each committed decision that writes one of
  the project's findings, saves its kind 12, 13, 14 or 15, or saves a
  home's revision that moves its areas, and a goal's or a
  milestone's filter where the written finding's blame names it, before
  the write or after (`../../domain/red-findings.md`, section 10); a
  holder that stops standing shows at the next mark. *Needs you watches
  it* with `triage`, `mine` and `state` `new`, for each project the
  person is in (`../pages/needs-you.md`, 1); *a goal's page* with
  `goal` (`../pages/goal.md`, section 2).
- **One finding, the read `Finding`:** `FindingRead { project, number }`,
  in the project's scope by a party with a role there. Its answer,
  `FindingAnswer`: its `FindingRow`, its `body`, its `filer`, a task or a
  party, and its `blame`, option, a `FindingBlame { strength, landings
  }`, `strength` a `BlameStrength`, `owned`, `suspected` or `unblamed`
  (the record's `none`), `landings`, at most 256, oldest first, each
  `BlamedLanding { commit, goals }`, `commit` fixed 32 as `BlamedGate`'s
  commits, `goals`, at most 64, each `BlamedGoal { goal, milestone,
  person }`, the last two options (`../../domain/red-findings.md`,
  section 3); or `no_finding`. Its routed goal and drop's reason are its
  row's.
- **A milestone's totals, the read `Milestone`:** `MilestoneRead {
  project, task }`, in the project's scope by a party with a role
  there. Its answer, `MilestoneAnswer`: `totals`, a `MilestoneTotals`,
  `task`, `done`, `failed`, `closed` and `live` (u32 each), `ended`,
  option, a wall, `last_landing`, option, a `MilestoneLanding`, `at`, a
  wall, `goal` and `change`, `spent` (u64), and `reds` (u32), its goals'
  uncleared red findings (`../../domain/red-findings.md`, section 10);
  or `not_milestone` (`../../domain/milestones.md`, section 7). A
  milestone's part carries the same `MilestoneTotals` (`parts.md`, 3).
  It moves `CLIENT_VERSION` by one.
- **Reds on goals and milestones** (`../../domain/red-findings.md`,
  section 10): the `findings` subject's `filter`, `FindingRow`'s
  `goal`, `reason` and `cleared`, `FindingAnswer`'s `blame` and
  `MilestoneTotals`' `reds` come together in the client's next layout,
  which moves `CLIENT_VERSION` by one, with no bridge
  (`../../draft/archive/redeploys.md`, section 8).
## 8. Dismissed facts
- **A person's facts, the subject `dismissed`:** of the party's own
  scope (jig's `client/domain/contract/watches.md`, 1.5), with no fields, its
  window unused; on the wire `Watching`'s `dismissed`. One subject for
  the deployment: the core names each watcher's party, and each
  watcher gets its own party's document (`../../domain/forge/attention.md`, 1). Its
  document, `Dismissals`: `dismissed`, the party's rows in their key's
  order, at most `DISMISSED` (8,192), each a `PersonFact`: `ToBegin {
  project }`; `GoalFrom { project, chat, goal, at }`, that the person started
  goal `goal` from chat `chat`'s document at the client's clock's `at`;
  or `Ways { project }`, Keep these with no edits on that
  project's ways (`../../domain/forge/attention.md`, 1); and a
  `KeepAsking { project, subject, at }` stored before Keep asking went,
  which no client writes, a `Dismiss` naming it refused, and no client
  reads. A start whose
  `forge.judge_projects` is past an eighth of that bound is refused, a party
  holding at most one `ToBegin` and one `Ways` a project (`../../protocol/configuration/limits.md`
  ). A party's rows are bounded by `DISMISSED` too, and all rows by
  `limits.dismissed()`: over either, `Dismiss` answers too large, and the link
  alone is lost: the goal has started, and the client draws no refusal for it. A
  fact reaches the watch of every client of the party's once it
  commits. *The client's forge side watches it once,* for the session, as
  it does `forges`, from when `me` is first delivered while the link
  is live, for every party: a watch refused or ended is kept as such,
  with no rows, and not opened again until the next sign-in. Its rows are
  the forge side's facts, which Home reads to compute To begin (`../pages/home-to-begin.md`, 1).
## 9. Changes
- **A project's changes, the subject `changes`:** of the project's scope
  (jig's `client/domain/contract/watches.md`, 1.5), for a party with a role
  there, its window unused; on the wire `Watching`'s `changes`,
  `ChangesSubject`: `project`. `Changes`' page watches it while open. Its
  document, `ChangesPanel`:
  - `project`;
  - `landing`, the branch to name while nothing is queued: the newest
    landing's into a landing branch, else the landing branch of the project's home repository
    (`../../domain/forge/adoption.md`, 12), else of its first, else empty;
  - `queues`, at most 32, by repository then branch, one per landing branch
    with ready changes, a change owning its queue, or red (`README.md`, section 3), each a
    `ChangesQueue`: `repository`, `owner/name`; `branch`; `red`; and
    `changes`, in order (`../../domain/forge/queues.md`), each a
    `ChangesQueued`: `task`, `title` (at most 256 bytes), `ready_since`
    and, on a queue's first row, `checks_since`, when the step it is at
    began, both nanoseconds since the epoch; `way`, `queue` or `turn`;
    `in_flight`, by turn, the train's live landing
    (`../../domain/landing-turn.md`, 2), a `TrainLanding`: its task, its
    first `member` and that one's title, `round`, `step`, `members`, its
    members that haven't left (`../../domain/landing.md`, 4.3), and
    `since`, when `step` began, 0 for a landing stored before that was
    kept; `waiting`, the queue's changes whole, before the rows' cut: a
    train's waiting changes, none in flight, or a forge queue's every
    change, its first among them; and `home`, whether it is the train of
    the home repository's landing branch
    (`../../domain/forge/adoption.md`, 12), which `status`'s `branch`
    and `red` name (11); and `batch`, at most 32, its landing in flight's
    other members that haven't left, in its order, as `ChangesQueued`
    rows. Past 32 queues the home's takes the last place;
  - `more`, the rows past `forge.changes_rows` (32 in `small`), counted
    across the queues, which fill in order; the changes queued are the
    rows listed and `more`;
  - `catching_up`, none, or while the forge of the project's home
    repository (`../../domain/forge/adoption.md`, 12), else of its first,
    catches up after a restart, its `CatchingUp`, as `ForgeRow`'s;
  - `landed`, at most `forge.changes_landed` (8 in `small`), newest first,
    across the project's repositories, a row for each change of each
    landing, each a `ChangesLanded`: `task`, `title` and `at`, the landing
    log's (`../../domain/after-landing-storage.md`, section 1); `commit`, the
    landing's, 32 bytes; `default_branch`, whether the branch the
    landing moved is its repository's landing branch, the main one
    (`../../domain/forge/adoption.md`, 12), whatever the forge's default
    branch; and `signed`, at
    most 8, the landing log's sign-offs of the change, in its order, each
    a `ChangesSigned`: `party`; `head`, the commit their review named, 32
    bytes; and `at`, when they reviewed, nanoseconds since the epoch
    (`../../domain/forge/change/gates.md`, 2, *Sign-offs kept at
    landing*);
  - `landed_more`, what `landed` cut;
  - `landed_default`, rows of `landed`'s kind with `default_branch` set,
    from the preceding 26 hours (an age of 26 hours is outside), newest
    first, at most `forge.changes_landed_default`. Use each repository's
    recent landing-branch history and any still-retained matching log
    entries missing from it, by repository, commit and member task
    (`../../domain/after-landing-storage.md`, 1). The recent history
    supplies the row when both lists have it. Goal-branch churn and a
    commit's reuse across branches do not hide a landing into main.
    A push from outside temper with no change has no row. The client's
    decoder has this row bound on its own, not the general list-row limit.
    Work and Home use these rows (`../pages/work.md`, 1; `../pages/home.md`, 1);
  - `landed_default_more`, the number of eligible retained rows cut by
    that document's row bound, not a count of rows outside its age window;
  - `landed_signoffs`, an optional `ChangesSignOffHistory` for Team's
    weekly figures: `rows`, the verification log's newest landing-branch
    rows before the age cut used for `landed_default`, up to the
    `forge.changes_landed` bound; and `more`, what it cut. Each row
    carries the change task, time and at most eight signer party
    numbers, not review heads or names. On a document
    from before it, Team reads `landed_default` and its `more` as before;
  - `attending`, at most 32, each change of the project in its held or
    repairing step whose row names no goal and no chat (*Where each row
    came from*), the step begun first first, then the lower task, each a
    `ChangesAttending`: `task`; `title`, as `ChangesQueued`'s; `since`,
    when its held or repairing step began, nanoseconds since the epoch,
    which a repairing `Attention` doesn't carry, the card's activity time
    while the change isn't queued (`../pages/work.md`, 1); and
    `attention`, an `Attention` (`parts.md`, 3) from the change's own
    record alone: `forge_held`, its hold's cause in the change panel's
    `Hold` and its hold's `since`, or `repairing`, its reason in the
    panel's `Reason`, as `parts.md`, 4 makes a change's facts, a repair
    the panel calls gating none, a task's hold below it not joined. So a
    change outside any goal or chat, which no list holds as a task row,
    says what needs attention on Work and Home
    (`../../draft/home-at-a-glance.md`, 6 and 7). The forge lists every
    such change of the project; the engine's root, filling provenance,
    drops each whose row names a goal or a chat and cuts the rest to 32.
    Every reader of the document has the same rows, a held change
    whoever requested it: its hold's cause and `since` are the change
    panel's, which every reader sees (section 4). Its held card on Needs
    you reaches its requester alone, so this row is what shows it to
    everyone else reading the project's Home and Work.
    A change both queued and here is one card, its attention this row's;
  - `attending_more`, what `attending` cut.

  On the wire, appended with their defaults, so the layout moves by its
  fingerprint, no version moving and nothing stored:
  `record ChangesAttending { task: u64 title: bytes 256 since: u64 attention: Attention }`,
  declared after `Attention`,
  and `ChangesPanel`'s `attending: list 32 ChangesAttending = []` and
  `attending_more: u32 = 0`; `TrainLanding`'s `members: u16 = 0` and
  `since: u64 = 0`; `ChangesQueue`'s `waiting: u32 = 0`, `home: bool
  = false` and `batch: list 32 ChangesQueued = []`.

  *Where each row came from* (`../../draft/archive/page-round-trips.md`, section
  4), from version 29: `ChangesQueued`, the in-flight `TrainLanding` (of
  its `member`) and `ChangesLanded` each end with `goal`, `chat` and
  `milestone`, each an option of `ChangeFrom { task: u64, title: bytes
  256 }`, the task's number and its chip's title: its goal, the change
  task's nearest tracked ancestor, as its task document's `goal` names it;
  the chat it came from, the root of its lineage where that root is on the
  charter of the project's chat template; and its
  milestone, its goal's requester where that is a milestone
  (`../../domain/milestones.md`, section 7). The engine's root assembles
  this provenance in `temper-engine-domain-views/src/changes_from.rs`
  from the core's live tasks, held memory-only by
  change task, at most 4,096, the least recently used dropped first; for
  a change whose task or an ancestor has ended and isn't held, it loads
  their ended rows, as an ended task read loads, and marks the subject
  when they arrive. Until then, and where a load fails, the row names
  none. `ChangesSigned` ends with `name`, an option of at most 256 bytes:
  the party as the project's people name it, its member's name or, where
  that is empty, its login (`../pages/team.md`, 1); none where the
  project's document doesn't list the party. Names are made with the
  document, so a member renamed shows at the subject's next mark.

  It is marked as a change enters, leaves or moves in a queue, as the step
  of the change that owns one changes, as a train's landing moves its
  step or loses a member, as a branch's red changes, at each
  merge, and wherever the forge saves a change into or out of its held or
  repairing step, or its hold's cause or its repair's reason changes, so
  that `attending` marks a change as it starts and clears.
## 10. Landed drafts
- **Gone,** with landed drafts (`../../domain/forge/drafts.md`, 3): no
  subject `drafts`, `DraftsSubject` or `DraftsPanel` on the wire.

## 11. What changed
- **What changed since the person last looked, the subject `status`:** of
  the project's scope, for a party with a role there, its window unused;
  on the wire `Watching`'s `status`, `StatusSubject`: `project`. `Home`
  watches it while open. Its document, `ProjectStatus`, is each watcher's
  own, the core naming the watcher's party (`../../domain/forge/attention.md`, 2):
  - `project`;
  - `landed`, u64, the changes landed into every landing branch of the
    project; `last_landed`, the time of the latest, option;
  - `brief`, option, `StatusBrief`, the watcher's own brief: `points`,
    one to four, each at most 200 bytes; `purposes`, at most four
    `StatusPurpose { name, pieces }`, a name of at most 80 bytes and at
    most 16 task numbers; `at`; `landed` and `main`, the counts it
    covers (`../../domain/forge/attention.md`, 3, *Heard*);
  - `unpaid`, bool: whether the watcher's last
    status run found nothing to pay for it (`../../domain/forge/attention.md`,
    3, *When nothing pays*);
  - `previous`, option, the party's last look of the sitting before, as
    of the read; and `seen`, u64, the `landed` count then;
  - `queued`, u32, what the subject `changes` counts, every member of its
    queues untruncated, the rows listed and `more` (9): kept by the forge
    domain, memory-only, per project, counted by the same rules that make
    that document's queues, both landing ways and their eligibility
    (`../../domain/forge/queues.md`), never by making the document. It is
    counted again for a project in each decision that marks the
    project's `changes`, and for every project at start once the forge's
    rows are restored; a count that moves marks `status`. So it always
    equals what `changes`, made then, counts, and `changes` is marked
    wherever a queue's members can move. Home's tile and foot instead add
    `waiting` and in-flight `members` in the `changes` document's `home`
    queue (9). `red`, whether the home repository's landing branch is red;
    and `branch`, its name, at most 1024 bytes, empty with no home;
  - `main`, u64, the pieces of work landed into main, a goal once and a
    change of no goal once (`../../domain/forge/attention.md`, 2);
    `last_main`, the time of the latest, option; `seen_main`, u64, the
    `main` count at `previous`. A page reads these for what landed;
    `landed`, `last_landed` and `seen` count every landing branch;
  - `read`, option, when the watcher last read their brief, and
    `read_main`, u64, `main` then; `writing`, bool, a run of theirs in
    flight; `recent_main`, at most 512 times, the pieces of work landed
    into main in the 26 hours before the read, oldest first;
  - `writing_since`, option, none when absent: the wall at which that
    run began, none where `writing` is false, so that Home says how long
    the brief has been written (`../pages/home-writing.md`, 1);
  - `brief_deferred`, bool, a brief deferred by cooldown for this sitting.

  Times are nanoseconds since the epoch. It is marked with the subject
  `changes`, and at a look, a run asked and a brief. A field moved here
  changes the client wire's layout, its version frozen
  (`../../protocol/wires.md`, 9): an older page is refused by name and
  reloads.
- **`Looked { project, act }`,** a FORGE request on the project's
  scope, `act` the `LookAct` `look`, `read` or `refresh`: the page's
  look, Dashboard chosen, or Brief's Refresh (`../pages/home.md`, 1;
  `../../domain/forge/attention.md`, 2). Its outcome is `looked`; past the
  bound of looks it is refused too large.
## 12. Approvals
- **The changes waiting on a person's review, the subject `approvals`:** of
  the party's own scope, with no fields, its window unused; on the wire
  `Watching`'s `approvals`. One subject for the deployment: the core names
  each watcher's party, and each watcher gets its own rows, which the root
  chooses by the watcher's role (`../../domain/forge/change/questions.md`, 2). Its document,
  `Approvals`: `rows`, at most 32, oldest wait first, each an `ApprovalRow`:
  - `task`, the change's; `project`; `goal`, option, the goal it was made under;
  - `forge`, u16; `kind`, `Kind` (`forgejo` or `github`); `owner` and `name`,
    at most 1024 bytes each; `pull`, the pull request's number; `address`, at
    most 2048 bytes, its files page on the forge's web address
    (`README.md`, 4.1), empty for none;
  - `title`, at most 256 bytes; `since`, when the change began waiting at
    its head;
  - the approval it waits on: `scope`, 0 for the deployment's rules or the
    project's number; `rule`; `role`; `required`; `counted`, the people
    counted so far;
  - `sets`, at most 6, each an `ApprovalSet`: `number`, u8, and `name`, at
    most 40 bytes, the sets of the approval's rule the change touches;
  - `whole`, whether its reviews were read whole;
  - `yours`, `ApprovalYours`: `counts`, `no_account`, `too_few` or
    `other_role`, whether the watcher's review would count and, if not, why;
  - who can still sign (`../../domain/forge/change/questions.md`, 2, *Who
    can still sign*): `signed`, at most 8, the people counted at the head;
    `can_sign`, at most 8, the people who can still give the next
    sign-off, the watcher first where among them; and `can_sign_more`,
    u32, how many more can past those. Each is an `ApprovalPerson`:
    `person`, u64, the deployment's person number, and `name`, at most 64
    bytes, empty where none is known;
  - `size`, option, `ApprovalSize`: the pull request's size at the
    head its reviews were read at, as the forge counts it
    (`../../domain/forge/change/questions.md`, 2): `files`, `additions`
    and `deletions`, u32 each, a count past 4294967295 kept at it; and
    `cut`, bool, whether one was; none where the forge gave none;
  - `bound`, option u64 with the default none, last: the instant the
    change's `sign-off` wait goes overdue, its record's bound as jig's
    core lists it, its readiness floored plus `waits.sign_off_ms`
    (`../../domain/forge/waits.md`, 4); none where the change reports no
    sign-off wait. It is the row's bound, *overdue* (jig's
    `client/domain/contract/documents.md`, 1, *an inbox*), so a client
    marks the card overdue past it as it marks an inbox need (`README.md`,
    4.1);

  then `more`, the rows past the bound; then `follows`, list 8 with the
  default empty, last: the follows whose person owner is the watcher
  and which ask them to start or skip a landing whose change ended
  without landing (`../../domain/forge/follows.md`, 4, *Its owner is
  asked*), one row a follow, by project then follow number, each a
  `FollowNeed`:
  - `project`, u32; `follow`, u32, its number; `task`, option u64, the
    follow's task;
  - `title`, at most 256 bytes, the follow's `follow list` line's head,
    `follow N: SOURCE BRANCH → TARGET TBRANCH`
    (`../../domain/forge/follows.md`, 7), cut at 256 bytes with `…`;
  - `after`, fixed 32, the oldest entry ended without landing, as
    `FollowEntry.after`; `change`, option u64, its change; `words`, at
    most 512 bytes, its state's words, its change's result's first line,
    cut with `…`; `others`, u32, how many more of its entries are ended
    without landing;
  - `since`, u64, and `bound`, u64: the follow's owner wait's *since*,
    as the top keeps it, and the instant it goes overdue, *since* plus
    `waits.sign_off_ms` (`../../domain/forge/waits.md`, 12), the same
    while the follow's task is held, when its report names none.

  A stopped follow, with no live task, gives no row. Times are
  nanoseconds since the epoch. Every client of the party's watches it once, for the session (`../pages/needs-you.md`, 1, *What the client
  keeps*). The engine fills `kind` and `address` from the
  forge's configuration as it does a change's panel's pull request's
  (`served.md`, 2).
## 13. Ways and views
- **A path, `BranchPath`** (`../../domain/forge/change/branch-path.md`): `repository`, option,
  `owner/name`, none for a project with no repository; `branch`; `stops`,
  at most 32, in order, the most a way's path whose branch lands into
  its parent's holds (`../../domain/forge/change/branch-path.md`, 2.1),
  every other path holding at most 24; `gathered`, option, none when
  absent, a `Gathered { first, end, recipe }` where the path's start is
  a gathering (`../../domain/forge/change/branch-path.md`, 2.1, *What a
  gathering repeats*): `first` and `end`, u32 each, the index of the
  first stop each gathered piece runs and the index past its last,
  `recipe` the gathered recipe's name, at most 32 bytes; and `stops`
  each a `Stop`:
  - `actor`, `Actor`: `person`, `agent`, `code` or `bar`;
  - `step`, `PathStep`: `ask`, `draft`, `plan`, `produce`, `produce_many`,
    `check`, `review`, `repair`, `approve`, `conflict`, `resolve`, `merge`,
    `catch_up`, `prepare`, `prove`, `turn`, `verify`, `branch`, `design`
    or `close_out`, the last two a goal's coordinator's
    (`../../domain/forge/change/branch-path.md`);
  - `words`, at most 64 bytes, as the path draws them ("you ask",
    "produce ×n", "an owner approves", "main");
  - `needed`, whether the stop is made only when needed, drawn outlined;
    `over`, at most 16 bytes, the small words over its own ("tests,
    review", "into goal"), empty for none (`../../domain/forge/change/branch-path.md`,
    *Drawn apart*);
  - `opens`, `Opens`: `nothing`, `charter` (`charter`), `rule` (`kind`,
    `scope`, `number`), `gate` (`number`, and `charter`, its reviews'
    charter, the role its card opens), `tier` (`name`), `queue` or
    `turn`;
  - `card`, `Card`: `who`, at most 128 bytes, as "an agent · holds a
    change until it approves", or a role's "For each chat: talks with
    you and asks for the changes"
    (`../../domain/forge/change/branch-path.md`, *The project's roles*); `name`, at most 64, as "the reviewer",
    "owner", "CI" or "main"; `facts`, at most 4, each a `Fact`, `label`
    at most 32 bytes and `value` at most 184, as "Model" and "Opus `../pages/accounts-words.md`, 1 ·
    high", "Can", "Asked to": the engine makes every value at most 128
    bytes but an agent's "Asked to", its instructions' first sentence
    in quotes, at most 184 (`../../domain/forge/change/branch-path.md`), so that the worst
    ways document and the worst view answer still fit one decision's
    delivery in the smallest profile; and `line`, option, none when
    absent, at most 184 bytes, the card's one line of what its actor is
    for (`../../domain/forge/change/branch-path.md`, 4, *A card's line*).
- **A project's ways, the subject `ways`:** of the project's scope, for a
  party with a role there, its window unused; on the wire `Watching`'s
  `ways`, `WaysSubject`: `project`. The root makes its document, since
  roles, charters and models are the core's (`../../domain/forge/change/branch-path.md`).
  Its document, `WaysPanel` (`../../protocol/configuration/settings.md`, 8):
  - `project`; `own`, the project's path; `rules`, a `PathRules`,
    the project's rules by path (`../../domain/forge/change/branch-path.md`,
    *Rules by path*): `rows`, at most 9, each a `PathRule`, `paths` at most
    256 bytes, `review`, `sign_off` and `lands` at most 64 each, an empty
    `review` or `sign_off` for none; and `note`, at most 160, empty for
    none; no rows where the project holds no rule by path; `may_change`,
    whether the reader may change the project's settings, an owner of it;
  - `files`, at most 16, `[]` when absent, each a `RepositoryFile`, a
    writable repository whose gates and tiers a file holds, takes or last
    refused (`../../domain/landing-settings.md`, 1.4), in adoption order:
    `forge` and `repository`; `name`, as the inventory names it, at most
    256 bytes; `stored`, a `FileState`, its own revision as last saved,
    `unread`, `absent` or `held`, the last two with a `FileRevision {
    number, commit }`, `number` a u64 and `commit` its hex, at most 64
    bytes; `taken`, option, the `FileRevision` whose file its gates and
    tiers in force came from at this start, none where kind 5's; and
    `refused`, option, a `FileRefusal { commit, words }`, its last
    refusal, `commit` an option as `FileRevision`'s and `words` at most
    1,024 bytes. A repository `unread` or `absent`, running by kind 5,
    with no refusal, gives no row. `stored` other than `taken`, a file
    held, changed or removed since the start, waits for the next start.
    `SettingAnswer` carries the same rows, as `files`, `[]` when absent,
    for a read of kind 4 or 5 of a project, and none for any other.
  - `offered`, at most 64, `[]` when absent, the project's ways from its
    home's last good revision, or the stock's where the home holds no
    `ways.toml` (`../../domain/ways/README.md`, 2), in `offer` order,
    each a `WayRow`: `name`, at most 32 bytes; `headline`, at most 120;
    `line`, option, at most 480; `exit`, option, an `ExitKind`, the
    chat's exit the way is where it has `takes` (`../../protocol/way-file.md`,
    4.4), none for a direct start; `takes`, at most 4, each an
    `ExitTake`; `path`, option, the way's path over the project for the
    reader (`../../domain/forge/change/branch-path.md`, 2.1, *A way
    offered*), none where its start lands nothing; and `faults`, at most
    16, `[]` when absent, each at most 1,024 bytes, as `FILE:LINE: why`,
    empty here, since the last good tree has none, and filled only by the
    read `WaysBatch` (below). `ways.toml`'s `[chat]` is no way and has no
    row. No rows where the home's `.temper/` is unread or no catalogue
    reads. Legacy readers of the panel still have `ways`; How work
    runs reads `offered` and `gallery` (`../pages/settings-workflow.md`, 1).
  - `gallery`, at most 32, `[]` when absent, the gallery's entries in its
    order (`../../protocol/way-gallery.md`, 2), each a `GalleryRow`:
    `name`, at most 32 bytes; `kind`, `GalleryKind`: `way`, `defaults`,
    `floor` or `grant`; `line`, at most 256; `needs`, option, at most 256,
    what a held entry waits for, none for a built one; `files`, at most 8,
    each at most 256 bytes, the paths of the files a built entry holds, in
    its order, what it sets, none for a held one; and `path`, option, a
    built way's path over this project for the reader, derived as
    `offered`'s with the entry's files laid over the home's last good
    tree, none for a default, the floor's settings, a grant or a held
    entry, which are listed and not drawn (`../../protocol/way-gallery.md`,
    2, *Drawn for a project*).
    `areas_from`, option, none when absent, a `HeldAreas { home,
    revision, names }` on a read of kind 14, where the home's last good
    revision holds `.temper/areas.toml` (`../../domain/areas.md`, section
    2): `home` the home's name as a `RepositoryFile`'s `name` gives it,
    `revision` its `FileRevision`, `names` the file's areas' names in
    order, at most 16 of 32 bytes; and `combine_from`, option, none when
    absent, a `HeldCombine { home, revision, main, other }` on a read of kind
    4, where that revision's `ways.toml` holds `[defaults] combine`
    (`../../domain/landing-share.md`, 4): `main` and `other` each
    `merge` or `squash`, as the file gives them, a member left out at
    its default.
  - `writing`, option, none when absent, a `WaysWriting { task, title }`:
    the project's live change written from a batch of ways, the newest
    where several live, `task` its number (u64) and `title` at most 256
    bytes (`../../domain/forge/change/written.md`, 7); and `own_ways`,
    bool, `false` when absent, whether the home's last good revision
    holds `.temper/ways.toml`.
  - `written_default`, option, none when absent: the choice written in
    the same catalogue that supplied `offered`, not the effective default
    for a reader. A `WrittenDefault` holds `key`, option of text of at
    most 32 bytes, none where the catalogue names no default. No record
    means the choice is unknown, not that no default was named.
  - `classes`, option, none when absent: the project's classes as
    `.temper/` gives them, a `ProjectClasses`, the table the forge's
    `decided` judges by (`../../domain/forge/attention.md`, 6, *The
    project's classes*), which How work runs draws
    (`../pages/settings-workflow.md`, 1, *What reaches you*); none only
    in a document an older build made.

  Marked at each committed change of settings, as a change written from a
  batch of ways is made and as it ends, at each decision that saves
  a repository's own revision, at each save of the home's `.temper/`
  revision (`../../domain/forge/temper-dir.md`), so that a landing that
  changes the project's ways redraws them by the watch's revision, at
  each adoption into the project or removal from it, and at a change of
  any person's role in the project, since how many hold a role words its
  sign-offs. A path's bounds are set so that the worst document the root
  makes, the stock's ways and the project's own path at 24 stops each,
  every `offered` row and every built way of `gallery` at 32, each stop
  of the largest agent's card, with its rules by path at every bound,
  fits one decision's delivery in the smallest profile.
- **A view, the read `View`:** `ViewRead`: `project` and `address`, at most
  512 bytes, a `view` block's line (`../pages/chat/conversation.md`, 3), read in the project's scope by a
  party with a role there. Its answer, `ViewAnswer`, holds a `View`: `way`,
  a `WayView`, `name`, `line`, `path` and `current`; `path`, a `BranchPath`;
  `proposal`, a `ProposalView`, `before` and `after`; `charter`, a
  `CharterView`, `charter` and its `card`; `rule`, a `RuleView`, `kind`,
  `number` and its `card`; `roles`, a `RolesView`, `roles`, at most 16,
  each a `CharterView` (`../../domain/forge/change/branch-path.md`, *The project's
  roles*); or `not_drawn`, `words`, at
  most 512 bytes, saying in a line why it is not drawn.
- **A proposal's items, the read `ProposalItems`:** its answer,
  `ProposalItemsAnswer`, holds the items and `owned_approval`, whether one of
  them is a landing rule with an enforcing approval covering a writable
  repository on an owned Forgejo (`../../domain/forge/change/questions.md`, 2), for its card's
  words (`../pages/settings.md`, 2).
- **A batch of ways drawn, the read `WaysBatch`:** `WaysBatchRead`:
  `project`; `offer`, at most 64 names of at most 32 bytes, and
  `default`, a way's name of at most 32 bytes or none: the batch's
  `ways.toml` `offer` and `default`; and `files`, at
  most 62, each a `BatchFile { path, text }`, `path` at most 256 bytes,
  `.temper/ways/NAME.toml` or `.temper/charters/NAME.md`, and `text` at
  most 16,609 bytes, each new or changed way's and charter's text. Read
  in the project's scope by a party with a role there, as the subject
  `ways`; how the batch is laid over the home's tree and judged is
  `../../domain/forge/temper-dir.md`, 4.1. Nothing is stored: the answer
  is the client's. A request past the client wire's bound on what one
  message carries is refused as any request is, so a client keeps a
  batch whole within it. Its answer, `WaysBatchAnswer`: `ways`, at most
  64, a `WayRow` for each name of `offer`, in its order, holding its
  path, or its `faults` and no path; `faults`, at most 16, each at most
  1,024 bytes, the batch's faults that name no offered way's file;
  `past`, u32, how many faults the judgement counted past its 16
  (`../../protocol/temper-dir.md`, 8); and `exits`, at most 64, each a
  `ChatExit`, the copy's record, the chat's exits the batch leaves, in
  `offer` order, none at all being legal.
## 14. The other records and bounds
- **The forge's documents' records:** its other reads, subjects and
  documents, and its other requests, beside `Adopt` and `SetUp`
  (`served.md`).
- **Bounds:** the schema's ceilings bound every record at both ends,
  and the generated worst cases price each. Within them, the client
  bounds its fields by its own limits (`family.md`, 4), and the engine's forge
  connector refuses what is past its own as too large (`family.md`, 6), so a
  record a client can make always decodes.

## 15. Open questions

None.
