# temper's parts of task rows

Provisional, 2026-11-17. From `../../draft/archive/page-round-trips.md`, sections
4, 5 and 8, milestone R2 of `../../draft/archive/page-round-trips.execution.md`,
on jig's mechanism (jig's `client/domain/contract/parts.md`), and from
`../../draft/home-at-a-glance.md`, section 7, for what needs attention,
and from `../../draft/steady-pages.md`, section 5, for a need's from line
on an inbox's rows (jig's `client/domain/contract/cards.md`, 4).
It gives temper's five kinds of part: what each holds and is made from,
how the engine makes them, what the pages ask and stop reading for them;
and how the pages read a list's ended group again by its mark. The changes'
rows naming their goal, chat, milestone and signers are `records.md`,
*A project's changes*; the trials' rows' run wait, `../../domain/trial.md`,
section 6.

## 1. In one page

- **Four kinds** (2), owner `FORGE`, at `CLIENT_VERSION`: a goal's, its
  newest report's headline, the milestone that gathers it, whether it
  holds a goal branch and where its closer stands; a chat's,
  its document's description; a milestone's, whole or so far, its
  totals and its goals as its card draws them; a change's, of any row,
  a change's or a chat's. A goal's, a
  milestone's and a change's say what needs attention in their piece of
  work (4, *What needs attention*), the client joining the reader's
  waits on you and wording it (5); and a
  need's, of an inbox's need row, what its card's from line names: its
  task's requester, and the milestone and the goal it comes from; and,
  for work a chat's offer started, the path its question took up to
  that chat.
- **Their records** (3) are the forge family's, from its version 29.
- **Made by the engine's root** (4) from the core's live state, the
  forge's rows and loads of notes and ended tasks, keeping memory-only
  what saves loads, and marked by their inputs.
- **The pages ask them** (5): the goals', chats' and milestones' queries
  name their kind, and the reads per row they replace go.
- **An ended group is read again only when its mark grows** (6).

## 2. The kinds

`temper-client-protocol-wire` names each kind's number and bytes, one
constant each; the engine declares them in the core's configuration
(jig's `domain/engine/views.md`, 2, `PartKind`, its connector `FORGE`)
and the client names them in its queries' `parts`, owner `FORGE`,
version `CLIENT_VERSION`.

| Kind | Number | Bytes | Inputs | Holds |
|---|---|---|---|---|
| `GOAL_PART` | 1 | 1,024 | `notes`, `records` | its newest report's headline and when it was written; the milestone that gathers it; whether it holds a goal branch; what needs attention |
| `CHAT_PART` | 2 | 1,024 | `notes` | its document's description |
| `MILESTONE_PART` | 3 | 32,768 | `line`, `delegates`, `delegate_notes`, `records` | whole or so far; its totals; at most 16 of its goals, each its line and its report's headline; how many more; what needs attention |
| `CHANGE_PART` | 4 | 1,024 | `records` | what needs attention; a change's landing into its goal's branch, its child's recipe and its step; the word its way gives what it does |
| `NEED_PART` | 5 | 2,048 | `line` | its task's requester; the milestone and the goal it comes from; its path up to a chat; a chat's card's question |
| `WORK_PART` | 6 | 2,048 | `line`, `records` | a work root's attention, reds, closing and direct live task facts |

- **Within the window:** the browser's and the terminal's windows are 16
  rows (jig's `client/domain/client/README.md`, section 11), so 16 rows,
  each with its line and a milestone's part at its bytes, fit what a
  view shows of one document (1 MiB; `../view.md`, 4). An inbox's window is the engine's to
  clamp, a need part counted at its bytes (jig's
  `client/domain/contract/cards.md`, 3). temper's tools name no part.
- **Of any row:** a kind is made the same way whatever the row's task: a
  goal part of a task with no report holds none. A milestone part of a
  task that is no milestone of the row's project is `failed`,
  `unreadable`. A need part is asked by an inbox watch of a need's row
  and made from the row's task, as a task row's is (jig's
  `client/domain/contract/cards.md`, 4).

## 3. Its records

The forge family's, from version 29, beside its other records
(`records.md`), each in the forge's envelope at `CLIENT_VERSION`:

```
record GoalReport { headline: bytes 512 at: u64 }
# hold: jig-client-protocol-wire's HoldCategory, encoded at jig's VERSION.
record AttentionHeld { task: u64 since: u64 hold: bytes 256 }
# hold: the change panel's Hold (records.md, 4).
record AttentionForgeHeld { since: u64 hold: Hold }
record AttentionFailed { at: option u64 }
# why: the change panel's Reason (records.md, 4).
record AttentionRepairing { why: Reason }
record AttentionReds { owed: u32 }
record AttentionClose { refusal: option CloseFailures }
enum Attention { held: AttentionHeld, forge_held: AttentionForgeHeld, failed: AttentionFailed, repairing: AttentionRepairing, reds: AttentionReds, close_repairing: boxed AttentionClose, held_repairing: AttentionHeld, forge_held_repairing: AttentionForgeHeld }
enum GoalClosing { none, closing, landing, resolving }
versioned record GoalPart { report: option GoalReport milestone: option u64 own_branch: bool = false attention: option Attention = none closing: GoalClosing = none reds_owed: u32 = 0 live_tasks: option u32 = none }
versioned record ChatPart { document: option bytes 512 }
# line: jig-client-protocol-wire's TaskLine, encoded at jig's VERSION, with no parts.
record MilestoneGoal { line: bytes 16384 headline: option bytes 512 }
enum MilestoneLiveGoals { landing, waiting }
versioned record MilestonePart { whole: option u64 totals: MilestoneTotals goals: list 16 MilestoneGoal more: u32 attention: option Attention = none live_goals: option MilestoneLiveGoals = none waiting_goals: option u32 = none }
record GoalBranchLanding { goal: u64 at: u64 }
enum ChangeStep { building, repairing, resolving, reviewing }
versioned record ChangePart { attention: option Attention goal_branch_landing: option GoalBranchLanding = none recipe: option text 32 = none step: option ChangeStep = none doing: option text 14 = none }
# ChangeFrom: records.md, *A project's changes*.
enum NeedNodeKind { build, repair, resolution, change, goal, milestone, chat, task }
record NeedNode { task: u64 kind: NeedNodeKind }
record NeedCard { asker: u64 question: u64 reach: Reach }
versioned record NeedPart { requester: option ChangeFrom milestone: option ChangeFrom goal: option ChangeFrom path: list 4 NeedNode = [] card: option NeedCard = none }
versioned record WorkPart { attention: option Attention reds_owed: u32 closing: GoalClosing live_tasks: option MilestoneLiveGoals waiting_tasks: u32 source_chat: option text 256 = none }
```

- **`WorkPart`:** made only for a live root started in a way
  (`../pages/work.md`, 1), with no note or ended-delegate read. Reuse the
  attention and reds joins of section 4, including failure and repair
  from the piece's own work. An own-branch closer supplies `closing` as
  for `GoalPart` below; a change's current place comes from `changes`.
  The whole live direct tasks of a gathering may supply a common state
  and waiting count as for `MilestonePart`, without the nested task
  lines; other roots need no common state. The part is supplemental:
  the root's task line still names it and carries its whole direct
  count, and In flight's bar counts that line's ordinary tally
  (`../pages/work.md`, 1, *How a bar counts*), so no page reads
  `waiting_tasks`; it goes, with its
  tombstone, in a change of its own (7). A missing part
  doesn't remove the piece. `source_chat` carries jig's work origin
  words only for the party who accepted the start: the source chat's
  title, its name where renamed, when jig can establish it from a live or
  retained record, else the opening title saved at acceptance (`../../domain/copies/offers.md`,
  3; `jig/docs/design/domain/engine/peers.md`, 5.2). Neither current
  requester ancestry nor the contents of the copy establish this origin.
  There is no client read for the chat and closing it doesn't remove the
  hover words.
  This is a new row kind at the existing family version
  (`../../protocol/wires.md`, 9).

- **`GoalPart`:** `report`, the newest note in the task's scope whose
  description begins `report: ` (`../../domain/agent/agents.md`, *A
  goal's report*), newest by `changed`, then the greater number: its
  `headline`, the description past `report: ` to its first line's end,
  and `at`, the note's `changed`; none with no such note. `milestone`,
  the task's requester where that requester is a milestone of its
  project (`../../domain/milestones.md`, section 7, as the root's
  `forge_route::milestones::of` finds it), else none. `own_branch`,
  whether the task holds a goal branch (`../../domain/forge/branches.md`,
  1), as the forge domain's holds tell it (`holds_goal_branch`): a
  branch its repository's adoption prefix names as a goal's, under any
  root and number, held by the task, so that a goal beneath a milestone
  and a prefix of several segments count, and a goal whose changes land
  one by one holds none. It is the engine's fact, never read from a
  path, and made afresh with each answer, as the part's other fields
  are: a goal takes its hold as it is made and keeps it for its life
  (`../../domain/forge/branches.md`, 1), so no mark of its own moves it.
  A part of an engine before the field reads `false`. `closing`, where
  the goal's closer stands (`../../domain/forge/branches-closer.md`, 1),
  is the engine's fact, made afresh with each answer from the live closer
  and the whole queue Home counts (`../pages/home.md`, 1.1, *Landing
  queue*). The first that holds:
  - `none` with no live closer;
  - `resolving` while its Land change, after joining the queue, is out
    of it resolving a conflict with main, the landing branch of the
    project's home repository;
  - `landing` while its Land change is counted in that queue, queued or
    a member of the landing in flight, even beyond the listed rows, and
    no Close or Catch-up step is being made, running or due to retry;
  - `closing` otherwise, including before the Land change first joins,
    after resolution until it rejoins, and while closing again for new
    work beside a live landing.

  A part of an engine before the field reads `none`. Appending
  `resolving` keeps the existing tags and `CLIENT_VERSION` fixed but
  changes the layout fingerprint (`../../protocol/wires.md`, 9). A
  derived layout plan carries the older variants and refuses a value
  holding `resolving` when the target layout lacks it; no written
  converter is needed (`skein/docs/design/data/codec/layouts.md`, 2).
  `reds_owed` is the count of uncleared reds blamed on the goal, as
  `attention` counts them, independent of which attention wins. Work
  takes a milestone's count from its totals. For an older goal part with
  `attention: reds`, that attention still gives the count. `live_tasks`
  counts the whole direct live delegate set, not subtree phases, for the
  folded Work progress bar. None if those facts aren't supplied.
  - *Why distinguish closing from landing* (the requester, 2026-12-03):
    a goal whose close's checks still run is not yet landing. Passing
    those checks alone does not put its Land change in the queue.
- **`ChatPart`:** `document`, the description of the task's
  lowest-numbered note whose description doesn't begin `work:`
  (`../pages/chat/document.md`, 1), whole; none with none.
- **`MilestonePart`:**
  - `whole`, its document's `concluded.at`
    (`../../domain/milestones.md`, section 3), none while so far;
  - `totals`, as the read `Milestone` answers them (`records.md`, *A
    milestone's totals*; `../../domain/milestones.md`, section 7), exact
    over all its goals, its `reds` counted as the part is made and never
    kept with an ended milestone's cached totals
    (`../../domain/red-findings.md`, section 10);
  - `goals`, its delegates, the live first by priority, the lower first,
    then the lower number, then the ended by newest `ended_at`, then the
    lower number; at most 16, and only while the record fits its kind's
    bytes. Each is its `line`, as jig's task query of
    `TaskQuery { project, parent: Some(M) }` gives it, with no parts, and
    `headline`, the goal part's `report.headline` of that goal;
  - `more`, the goals it doesn't list: its totals' `done`, `failed`,
    `closed` and `live` together, less those it lists;
  - `live_goals`, the common state of the goals it counts live: `landing`
    if every one has the closer's `landing` figure, `waiting` if every
    one is waiting for dependencies or room or held by a placed hold
    alone. It uses the whole live delegate set, not the goal lines it
    draws (jig's `domain/engine/peers.md`, 5.2). No live goals, mixed
    states, or incomplete facts give none. It is an appended optional
    field, default none at an older layout; it moves no version.
  - `waiting_goals`, the number of live goals in the Waiting phase,
    counted from the same whole live delegate set, not the listed lines.
    None if the facts aren't supplied.
- **`ChangePart`,** of any row, a change task's and a chat's being the
  rows that ask it (5). `goal_branch_landing`, only for a change, is
  the owning goal and recorded observation time of its landing into
  that goal's branch (`../../domain/forge/change/records.md`, 1).
  No clock for an older row without evidence. `recipe` is the recorded
  name of a change procedure's child from the change in its requester
  (`../../domain/ways/README.md`, 7), not a charter name. Work uses it
  only when Jig's line names no recipe. The writer's name is kept in
  the resolved change parameter and its saved rule. At admission of a
  writer or gate child, the change associates the selected recipe name
  with that task number; a review shared with the floor takes its name
  from the way-gate alias. Keep the bounded display fact with the change
  when the child ends or a new delegate replaces it. It adds no recipe
  edge. An unnamed job, floor-only gate or handed producer doesn't take
  a guessed name. The older layout defaults to no names. `step`, only
  for a change, what it is doing, from its row's state, a held change
  by the state it was held at: `building` while it produces or waits
  for its producer's push, `repairing` while it repairs, whatever the
  repair's reason, `resolving` while a resolution of a merge conflict
  runs, `reviewing` while its gates review or judge it or are being
  cancelled; none in every other state, its checks, its queue, its
  landing and its end among them, and for any other row. The row's
  task is marked when its step moves, as when its attention does, so
  a watch sees each step (`../pages/work.md`, 1, *A change's step*). It
  is appended with its default, so a part of an engine before reads
  none; it moves the client wire's layout, its version frozen
  (`../../protocol/wires.md`, 9). `doing`, of any row, the word the
  way's recipe gives what the row's task does, as the engine resolves
  it (`../../domain/ways/doing.md`, 3): a change's producer's while
  its `step` is `building`, its running gate's while `reviewing`, a
  producer's or a gate's task its recipe's, a task of a way's agent or
  person recipe that recipe's; none where its recipe names none, in a
  change's every other step, and for any other row. It is UTF-8 of 1 to
  14 bytes, as the way file bounds it. The row's task is marked when
  its word moves, as when its step does. A client words it only in
  place of the generic running word and the building and review steps
  (`../pages/work.md`, 1, *A way's word*); with none it words the row
  from `step` as before. Appended with its default, so a part of an
  engine before reads none, it moves the client wire's layout, its
  version frozen; the requester chose it on 2026-12-12. `attention`, appended to
  `GoalPart` and `MilestonePart` with its default, so a part of an engine
  before reads none: what needs attention (4, *What needs attention*),
  none where nothing does. `held`, a task's own hold, by its `task`, its
  hold's category, jig's own value encoded through jig's translation as a
  milestone goal's `line` is, and `since`, when that hold began, the
  record's `held_since`; `forge_held`, a change the forge holds, by its
  cause and its hold's `since`; `failed`, a goal ended failed, `at` its
  ending, none where the milestone's totals count one its part didn't
  read; `repairing`, a change repairing, by its reason; `close_repairing`,
  the close-check reason for `repairing`, with `refusal: option CloseFailures`
  (`../../domain/forge/change/repairs-releases.md`, 1), `none` as the
  piece prepares to check again. An older stored refusal with no names
  uses a present refusal with no names or omissions; `held_repairing`
  and `forge_held_repairing`, the same hold payloads but reported as
  repairs (4), with the hold's own reason, worded as for a held task or
  landing without the held age; `reds`, the reds after landing owed.
  Times are nanoseconds since the epoch. These
  fields and the new kind change the client wire's layout, its version
  frozen (`../../protocol/wires.md`, 9).
- **`NeedPart`,** of an inbox need row's task T, each field a
  `ChangeFrom`, a task's number and its chip's title cut at a character's
  boundary to its bytes: `requester`, T's requester where it is a task;
  `milestone` and `goal`, walking T's requesters root first, the first
  that is a milestone (`../../domain/milestones.md`, 2) and the task after
  it toward T, or T itself where T's requester is that milestone; none
  where no ancestor is one. The walk reads only the row's project's live
  tasks: an ancestor of another project, or not held live, ends it. So a
  card's from line (`../pages/needs-you.md`, 1, *The card*) names its
  milestone and goal with no read of its task, and a person task in
  words, whose line names its requester, names that requester's: the
  part's milestone and goal, none where that goal is T itself. Its kind
  and record change the client wire's layout, its version frozen.
  - *`path`,* the nodes a question passed on its way to its person
    (`../../draft/autonomy-dial.md`, 5.2;
    `../../domain/copies/following.md`, 5), the asker first. Its need
    stands under T, the task asked (a chat for its work's question:
    jig's inbox keeps a conversation's questions under the
    conversation), and jig hands the need row's facts the question and
    its sender, a live task of the project, with the sender's requester
    chain (jig's `domain/engine/views.md`, 2, *An inbox's rows carry
    their cards and parts*). The walk goes from that sender up its
    requesters, each task a node, up to and with the first that is a
    chat holding a copy whose requester is a person
    (`../../domain/copies/README.md`). Where the sender is a change
    whose question passed up stands at its requester
    (`../../domain/forge/change/questions.md`, 1), the agent that asked
    it comes before the change: `build` for its producing task,
    `repair` for a repair, `resolution` for a resolution. Each other
    node by what the forge knows it as: `change`, `goal`, `milestone`,
    `chat`, else `task`. Empty for a need that is no question or whose
    sender is no live task, and where the walk reaches no such chat
    within 4 nodes or leaves the project's live tasks. Each question's
    need asks its own part, so two questions a chat holds draw two
    paths, and a change passes one question up at a time, so the path
    stands for the need's life. Appended with its default, it moves the client wire's
    layout, its version frozen, and a part of an engine before reads
    none. A chat's card's need walks the same from the card's asker
    (`card`, below), the card's requester, the chat, ending it.
  - *`card`,* of a person task that is a chat's card
    (`../../domain/copies/following.md`, 5): the question it asks
    about, by its asker and number, from jig's card link, and the reach
    of the chat's call that made it, from the forge's card record; none
    for every other need, and where the record is gone. The engine's
    root joins it as it joins the path, from the live tasks and the
    forge's records. Appended with its default, it moves the client
    wire's layout, its version frozen, and an older client reads none.

## 4. Made by the engine's root

- **Asked once per answer** (jig's `domain/engine/views.md`, 2): the
  core's `parts::Ask::Lines` for the forge's connector reaches
  `temper-engine-domain`'s root. Its `temper-engine-domain-views` crate
  assembles the parts in `src/parts.rs`; the root's `route/parts.rs` routes
  loads and answers `parts::Up::Lines` in the same decision where all it
  needs is in memory, else after its loads. The read model
  encodes each record itself, synchronously, through a pure encoding in
  a crate below it (the root can't name the service's vocabulary, which
  names the root): the family's records as `temper-client-protocol-wire`
  encodes them, a milestone goal's line through jig's own translation of
  a `TaskLine` at jig's `VERSION`, made public where jig keeps it, never
  copied. The service's family vocabulary
  (`temper-engine-service-vocabulary`) re-exports that encoding and
  makes no second one.
- **From memory:** the core's live tasks (a goal's requester; a
  milestone's live delegates and their lines; a live milestone's
  `concluded`), the forge's closer rows, for a goal's `closing`, and
  the forge's milestone rows, its totals made as
  `temper-engine-domain-views/src/milestones.rs` makes them for `Milestone`.
  A need's part from the core's live tasks alone, and for its `path` the
  forge's copy records and its change's record too: a need waits on a
  live task (jig's `client/domain/contract/cards.md`, 3), so it loads
  nothing and is never `busy`.
- **From loads,** through the root's archive reads (`archive.rs`), as its
  note reads and ended task reads load: a goal's notes by description in
  its scope's index; a chat's notes, its scope's first entries; a
  milestone's ended goals, its ended delegates' index (jig's
  `protocol/store/loads.md`, 3) joined as the core's ended read of
  `TaskQuery { parent: Some(M), phase: Ended }` joins them, its first
  four pages; an ended milestone's `concluded`, from its ended row. A
  load that can't be placed, the root's reads full, answers that part
  `failed`, `busy`; a load failing or finding nothing to make it from,
  `unreadable`.
- **Kept, memory-only:** the root keeps what it loaded, by task: a goal's
  newest report or none, a chat's document or none, a milestone's ended
  goals' lines and its `concluded`, with the ended count they were made
  at. At most 4,096 entries, the least recently used dropped first, and
  none across a restart. A note saved or erased in a decision the root
  routes drops the entry of the task in whose scope it is; a milestone's
  ended goals are made again when its ended count moves, and a goal's
  headline in them comes from that goal's own entry.
- **What needs attention,** a goal's, a milestone's and a change's
  `attention`: code's facts, never an agent's words, joined over the
  row's piece of work, every one of its tasks and changes, not only
  those a part lists:
  - *a goal's* piece is the goal, every live task below it, and the
    forge's change of each; *a milestone's*, the milestone, its goals,
    live and ended, every live task below them, and the forge's change
    of each; *a change part's*, of any row, the row's task, every live
    task below it, and the forge's change of each: a change task's, the
    change and its tasks; a chat's, the chat, its changes and their tasks
    (`../../draft/home-at-a-glance.md`, 6, a chat holding changes). A row
    whose piece holds no task held and no change held or repairing has a
    change part with none;
  - *the facts,* the first that holds in this order: `held`, a task of
    the piece held, or `forge_held`, a change the forge holds, its cause
    standing for its task's own hold, unless the hold reads as a repair;
    `failed`, the goal ended failed, or one of the milestone's goals;
    repairing (a change's repair step, a hold the goal or closer can
    resolve, or a close check being repaired); and
    `reds`, the uncleared reds after landing blamed on the goal or the
    milestone, counted as a milestone's totals count its `reds`
    (`../../domain/red-findings.md`, section 10), none on a change's. A
    gate's or a close check's refusal is no failure: its change or goal
    repairs or holds, and says so. *Waits on you* comes before these facts: it is the reader's, the
    client joining it from the needs it holds (5), never the part;
  - *a hold the work can resolve:* if the hold's decision awaits its own
    live, unheld goal or that goal's live closer, stand the corresponding
    repairing fact in place of the hold. Use the goal and holder facts of
    that task, not the milestone or another goal in the part. A rejected
    decision or a wait on someone else (including a person or role)
    leaves the hold as held, as does a held or ended goal. A goal's own
    non-placed hold stands before the child hold it prevents resolving,
    where both are in the piece. A placed hold alone stays paused and
    does not obscure a hold the work cannot resolve. These facts do not
    change any task's phase or the authority to release it.
  - *a close check:* a live goal can repair its closer's refused close
    (`../../domain/forge/branches-closer.md`, 1). Stand `close_repairing`
    in place of both the forge hold and the same close task's own hold
    for that piece, from the refusal until a fresh close job is admitted.
    While the refusal stands at the goal branch tip it judged and the
    close hold is still in force, give the names it kept. On release or
    confirmed movement of that branch, the old verdict is not current;
    show preparation for another check without its names, including
    any wait for the goal's new work and the start of a superseding
    attempt before it admits its job. A fresh hold after checking the
    pins again is current at those pins. A missing or older observation
    cannot invalidate a refusal; use the forge's accepted observations,
    including a move outside its writer, not a notification alone.
    A non-placed hold on the goal takes precedence over its close. A
    close itself remains held, not repairing, for a held or ended goal,
    a rejected decision or a wait on someone other than that goal or
    closer, as for any hold (jig's `domain/engine/peers.md`, 5.2). This
    special reason also covers routing and preparation before the
    replacement is checked. For a milestone closing its own branch,
    use the milestone and its closer for that close check alone
    (`../../domain/milestones.md`, 12). Other holds keep their place;
  - *within a fact,* the oldest: the hold begun first, either kind; the
    failed goal ended first among the ended goals the milestone's part
    reads (3), `at` none where its totals count a failed goal none of
    those is; the repair begun first, using the hold's start for a hold
    that reads as repairing; a tie the lower task first;
  - *from memory:* the core's live tasks, the forge's change rows and its
    findings, and the ended goals the milestone's part already reads; it
    loads nothing of its own, and its visibility is its row's: only the
    row's project's tasks, changes and findings are read.
- **Marked by its inputs** (jig's `domain/engine/views.md`, 2): a goal's
  and a chat's part by their notes; a milestone's by its line, its
  goals' lines and their notes, by its forge row, and by its reds: the
  root sends the forge's `parts::Up::Marked { tasks }` naming M wherever
  the forge's row of M changes (its last landing, its end), and wherever
  a decision writes a finding whose blame names M, before the write or
  after (`../../domain/red-findings.md`, section 10). A goal's too by
  its closer and the Home queue: the root sends `parts::Up::Marked`
  naming the goal and its direct milestone, where there is one, when
  the part's `closing` changes, whether from saving or forgetting the
  closer row or from the Home queue facts alone. The goal's phase or
  hold moving also marks the milestone by jig's task marks. What needs
  attention is marked as it changes and as it clears: a task held,
  released or ended marks its ancestors' rows through jig's own task
  marks, as does a change to the hold's decision; the core also marks
  rows that depend on the goal or closer for that hold. The root sends `parts::Up::Marked` naming a change, its goal,
  that goal's milestone and its chat, as the changes' rows name them
  (`records.md`, *A project's changes*), wherever the forge saves the
  change into or out of its held or repairing step. The close-check
   fact is also marked on release, when the branch is known to have
   moved, and when its closer takes a different close step or the
   next check starts, even if the closer's `closing` does not change.
   Mark a goal too wherever a finding's
  blame names it, as it names M. A need's part by its task's line: an
  ancestor's words amended show at the row's next mark, as a member
  renamed shows in the changes' rows (`records.md`, *A project's
  changes*).
- **Visibility** is its row's (jig's `client/domain/contract/parts.md`,
  4): a part reads only within its row's project.

## 5. What the pages ask

`temper_client_domain_forge::parts` holds the client's side: `asks`,
each kind's `PartAsk`, and `goal`, `chat`, `milestone` and `change`, each the
row's part of its kind decoded from its `TaskLine`: `Some` for a value
under `FORGE` at `CLIENT_VERSION` that decodes, `None` for anything else.

- **What needs attention, joined** (`../../draft/home-at-a-glance.md`,
  7): one pure function of the client domain's,
  `temper_client_domain::pages::attention`, gives each In flight card of
  Work's placing (`../pages/work.md`, 1, *What goes where*) what needs
  attention in its piece of work as the reader sees it, the first that
  holds, *waits on you* before any fact in 4's order:
  - *from its part:* a milestone's card its milestone part's `attention`,
    a goal's its goal part's, a chat's its change part's, the chats' query
    naming `CHANGE_PART` beside `CHAT_PART` (below); its goal lines and
    change rows add nothing, their piece being the card's. A change's card
    of no goal or chat, which no list holds as a task row, takes its
    `attending` row's `attention` from the changes' document
    (`records.md`, *A project's changes*), none with no such row;
  - *waits on you,* the reader's own, from the needs the client holds,
    the needs Needs you merges (`../pages/needs-you.md`, 1): an inbox row
    of the project's needs watch names the card's piece where its
    selection's `goals`, its task's requester ancestry (jig's
    `protocol/store/loads.md`, 3), hold the card's task, a goal line's
    task on it or a change row's; a question's row names it too where
    the task that asked, its card's `from`, is one of those, since the
    asked task keeps a question, so a delegate's question to a
    conversation its person answers is the conversation's row (jig's
    `domain/people/README.md`, 5) while the work waiting on its answer
    is the asker's: the row's own card, or the question the client holds
    read where its card was left off, none where neither is held; an
    approval names it where its change or its goal is one of those; a
    finding of the person's names none. Each need once; its count,
    whether every one is a question, and the oldest one's `at`;
  - *a part not made:* the card's part last decoded (*A part not made*).

  Work's In flight orders by it (`../pages/work.md`, 1, *What goes
  where*). A positive independent reds count gives the reds rank when
  no higher fact holds. The line's displayed state is separate from
  rank (`../pages/home.md`, 1, *Work*).
- **What needs attention, in words:** one function,
  `temper_client_view_parts::shared::attention::reason`, in the
  browser and the terminal, gives a card's joined
  attention its one line, fixed per fact and filled with code's facts: "Held 3 h:
  an effect failed for good.", the hold's span by `../view.md`, 6's
  short span and its category's or cause's words as a held card and a
  change's panel say them; "A goal failed at 14:20.", by `../view.md`,
  6's *clock*, "A goal failed." with no `at`; "Repairing: CI failed at
  its updated head.", the reason in its panel's words; for a current close
  refusal, "Repairing: the close check refused the branch: F1, F2 and N
  more." The line holds 256 bytes; it takes a prefix of whole failure
  names in refusal order, with `, ` between names and ` and N more`
  where some are left out. Where none fit, use `N more` without `and`;
  if the row has no failure facts (an older stored refusal), end after
  `branch.`. For a release or a moved goal branch awaiting a check, the
  line is "Repairing: preparing to check the branch again."; "Two reds after
  landing owed.", "One red after landing owed.", the number in words
  from two to nine, digits from ten; "Waits on you: one question.",
  "Waits on you: two questions." where every need it counts is a
  question, else "Waits on you: one need.", "Waits on you: three
  needs.", the number in words from one to nine, digits from ten.

- **The goals' query** (`../pages/work.md`, 1, *Goals*) names `GOAL_PART`,
  its live watch and its ended reads alike. A row's headline and its
  byline take its part's report, a goal's milestone (`Milestones::of`,
  `../pages/milestone.md`, 1) its part's `milestone`. The report reads,
  one per row, go, and so do the reads of a goal's requester to learn
  whether it is a milestone. Home's Progress reads the same rows (`../pages/home.md`, 1, *Progress*).
- **The chats' query** (`../pages/chats.md`, 1) names `CHAT_PART` and
  `CHANGE_PART`, its change part saying what needs attention in a chat
  holding changes (*What needs attention, joined*); a row's
  document is its part's. The project's notes by page go.
- **The milestones' query** (`../pages/milestone.md`, 1) names
  `MILESTONE_PART`: a drawn milestone's whole, totals, goals and `more`
  are its part's, its goals drawn in the order they joined, as before.
  Its document read, its totals read, its goals' watch and their ended
  pages go, and a milestone's goals outside the project's goal windows
  still draw. A milestone's page (`../pages/milestone.md`, 3) lists every
  goal and keeps its own reads, but its goals' query names `GOAL_PART`,
  so its reports, one per goal, go.
- **The project's needs watch** (`../pages/needs-you-state.md`, 1, *The
  project's needs*) names `NEED_PART`: a card's from line takes its
  requester, milestone and goal from its row's part
  (`../pages/needs-you.md`, 1, *The card*), and the read of its task
  goes. A row keeps the part last decoded for its `cursor`, as a list's
  row keeps its task's (below).
- **A goal opened on Work** (`../pages/work.md`, 1, *Opening a line*)
  watches its direct delegates by parent and project and asks the same
  query's ended group, in order by task number for the opened rows.
  The engine gives them `CHANGE_PART` in those deliveries. As on the
  goal page, a live row wins over its ended copy, and cancelled tasks
  and grandchildren aren't shown. Use the same ended-group marks and
  deduplication rules; end its reads when folded, removed or left.
  A different goal's read or a stale delivery cannot populate this row.
  This is outside the cold budget and no read is made for a milestone
  opening or a folded row.
- **A goal's page** (`../pages/goal.md`, 2): the query that finds its
  own line names `GOAL_PART`, and the page reads whether the goal lands
  whole from that line's part, `own_branch`. It keeps the part last
  decoded for its line as a list's row does (below); with none decoded
  yet, it draws as a goal with no branch. A milestone's page's own line
  asks no part.
- **A part not made,** `not_served`, `unknown` or `failed`, is no answer
  for its row (`../pages/README.md`'s opening): the row keeps the part
  last decoded for its task in the list that holds it, for as long as the
  page holds that list, and draws from it, its report, its milestone, its
  document, its totals and goals alike. A delivery or a read whose part
  decodes replaces it whole, one saying the goal has no report or no
  milestone included. The engine makes a list's rows with `failed`,
  `busy` parts where its loads are full (jig's
  `client/domain/contract/parts.md`), so a running project's list is
  delivered now with its parts and now without them; what the page
  draws doesn't move. Only a row whose part has never decoded in the held
  list is drawn as with no report, no document, or a milestone with
  nothing read. The client reads nothing in its place, and the row's next
  delivery or read brings it. The kept parts are bounded by the list's
  rows: a row that leaves the list takes its part with it, and leaving
  the list (`../pages/milestone.md`, 1, its lifetime) drops them all.

## 6. Ended groups by their mark

- **Read again only when the mark grows:** Work, the goals', chats' and
  milestones' lists, `HasGoals`'s milestone fact
  (`../pages/milestone.md`, 1) and a milestone's page's goals (its
  section 3), read their ended group's first page on
  opening, and again only on a delivery of their live watch whose
  `ended_mark` is greater than that of the ended read they hold (jig's
  `client/domain/contract/parts.md`, 6). A first delivery with the same
  mark and a live row's change alone cause no reread.
- **A read under way** when the mark grows is followed by one more read
  once it answers, where its answer's mark is below the delivery's.
- **Older pages,** "More goals" and "More closed chats", are as before.
  Work's "Show more" follows the ended cursor, replacing the loaded
  prefix on a first-page refresh (`../pages/work.md`, 1).

## 7. Open questions

- **Kept parts across a restart:** a restart makes every part from loads
  again. Default: nothing kept, as the draft's section 8 keeps nothing.
- **A goal page's own report** (`../pages/goal.md`): it reads the whole
  report, beyond a row's headline, as before. Default: it stays a read.
- **`WorkPart`'s `waiting_tasks`** has no reader once In flight counts
  its root line's ordinary tally (3, *`WorkPart`*). Default: the engine
  keeps sending it until a change of its own drops it with its
  tombstone (`skein/docs/design/data/codec/README.md`, 3).
