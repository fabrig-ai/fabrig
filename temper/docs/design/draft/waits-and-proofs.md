# waits-and-proofs: agents judge; mechanics keep time, watch and prove

Draft, 2026-12-06, on the user's word, from chat 36813, revised the same
day after a review by gpt-6.2-sol. Goal 36520 had fixed a failing test,
then deferred its finding with a six-hour timer. That timer held off the
closer that would have landed the fix, so each waited for the other.
Behind that deadlock are two gaps. An agent may choose its own waits:
an instant, any task it reads, any topic. And the design closes a
finding by an agent's act or by a claim nothing checks, but a red. This draft makes time,
attention and proof mechanics, and leaves agents the judgement alone.
Where it narrows another draft, that draft says so where it is
narrowed (12). Its reasons are in
[waits-and-proofs.notes.md](waits-and-proofs.notes.md).

## 1. In one page

1. **The rule** (3). Mechanics are code, judgement is an LLM's
   (`jig/docs/design/domain/model.md`, 1), extended: time, attention and
   proof are mechanics. No agent sets a timer, picks a source to hear or
   polls. No agent opens, moves or closes a record of outcome by hand;
   it judges: routes, hands on, claims a fix, drops with a reason. A
   change outside the deployment that has no event of its own reaches
   work through a connector's mechanical poll.
2. **First, alone: a deferral holds no closer off** (4). What a
   deferral installs is never awaited for its holder's closer. This
   ends 36520's deadlock whatever else lands.
3. **A standing role's cadence and topics are data** (5), installed
   before any agent loses the tools that set them today.
4. **Waits by construction** (6). A work agent's one waiting act is to
   park. What wakes it is installed by the acts that make its work.
   Which of its own delegates' results wake it, it marks `wake` as
   freely as it schedules them. The subscribe family and the instant
   leave every agent, and a deferral names only the holder's own work.
5. **Findings closed by proof** (7). Each finding's proof is recorded
   when it is filed. A change claims it; a mechanical run or a person's
   acceptance proves it after landing; its state moves by events alone.
   Triage stays judgement, and so does a drop.
6. **A routed finding is part of its goal's acceptance** (8). A goal
   holds no finding to settle or defer. Its closer lands only once each
   finding routed to it is claimed or returned, and the goal never
   waits for the proof.
7. **Charters** (9), **the store and the wires** (10), **how it's
   tested** (11), **the other drafts** (12).

## 2. Where it starts

| What happened | Source | Section |
|---|---|---|
| 12-06 08:53Z: change 36521 of goal 36520, "Pin Ask chat's start defaults", merged into the goal's branch (d4267a5416), fixing the test finding 2/276 names; the goal's note said nothing else was left. The goal had been started from the user's answer to question 36513 | the user's account of goal 36520's history, in chat 36813 | 8 |
| 08:54Z: the goal deferred finding 2/276 "until the goal lands in main" with a six-hour timer, ending 14:53Z, and parked. Its brief offered the routed finding as a holding to settle or defer (`jig/docs/design/domain/engine/briefs.md`, 1.5), and a deferral admits an instant (`jig/docs/design/domain/tasks/deferrals.md`, 3) | the same | 4, 6, 8 |
| No closer was made and no landing started; main (194de48d2e, 12:03Z) still failed the test. A timer holds off a closer; the holding and a watch of the task's own end don't (`jig/docs/design/domain/tasks/lifecycle-endings.md`, 3), so the finding waited for the landing and the landing for the timer | the same; the mechanism, the cited design | 4 |
| The stock charters tell agents to choose their own waits: the goal's and the roles' to `subscribe` to a person task they ask; the coordinator's, to a dependency that blocks an answer; the designer's, to a change; the standing role's to set a weekly timer; the role, porter, prover and triager charters to "Subscribe to what concerns your work and set your timers"; the triager's lets a deferral wait for "a time at most six hours ahead" | the files 9 names, read 12-06 | 5, 6, 9 |
| A red is cleared in its record by a run that passes its tests (`temper/docs/design/domain/red-findings.md`, 6). The design closes every other kind on a `Fixes #n` or `Fixes-finding: n` claim once its landing is cleared, and nothing would check the fix (`temper/docs/design/domain/findings.md`, 7); the code builds neither that close nor findings' issues yet (`temper/docs/design/domain/findings.status.md`) | the cited design and status | 7 |

## 3. The rule

jig's `jig/docs/design/domain/model.md`, 1's bullet *Mechanics are code,
judgement is an LLM's* gains this, in a section of its own in that
document:

- **Time is the mechanics'.** Every instant that moves work is one of:
  - a backstop jig keeps: a question's bound and pass-up, a reminder's
    pace, the six-hour raise, a deadline, a budget's period, a stall;
  - a cadence a party set as data: a recurring task's period, a
    standing role's cadence (5);
  - a connector's poll (below).

  No agent names an instant or a period (the user, 2026-12-06: "those
  owners are never agents, they are mechanics").
- **Attention is the mechanics'.** What an agent hears follows from what
  its task holds and is: its delegates, its questions, its
  dependencies, its holdings, its proposals and escalations, and the
  topics its work item or its role carries. An agent names no source to
  hear: no task outside that, no topic, no timer. Which of its own
  work's results wake it is its own choice, made as freely as it
  schedules that work (6).
- **The outside world is a connector's.** A change outside the
  deployment with no event of its own reaches work as news from a
  connector's poll: a procedure that reads the system at a period the
  connector declares, keeps the last value it read, and turns a
  difference into news on a topic, as the forge's keep-up reads the
  forge (`temper/docs/design/domain/forge/keeping-up.md`, 2). Whoever
  builds a feature that tracks something with no such connector, a
  third-party release say, builds its poll; no agent is told to look
  again later.
- **Records of outcome move by events.** A finding, a landing or a
  verdict moves by what the mechanics observe: a filing, a landing, a
  run, a person's acceptance. An agent's acts on one are judgements:
  route, hand on, return, put in the backlog, drop with a reason, claim
  a fix.

## 4. First: a deferral holds no closer off

- **The rule,** in the closer case of the shared predicate alone:
  `jig/docs/design/domain/tasks/lifecycle.md`, 2's sentence on what is
  not awaited for a closer, `jig/docs/design/domain/tasks/lifecycle-endings.md`,
  3 beside *A connector's holding does not hold it off* and *Nor does a
  watch of its own end*, and `jig/docs/design/domain/tasks/deferrals.md`,
  4's *Nothing left to await*: **nor does what a deferral installs.** A
  deferral's watch or timer is not awaited for its holder's closer. What
  it defers is awaited as itself: a question the task holds still holds
  the closer off, a connector's holding still doesn't. For a task its
  result ends, and for the notice of *nothing left to await*, every
  watch and timer counts as before.
- **Its condition stays installed** when the closer is made, and its
  ordinary end rules apply: met, dead, six hours past its *since*, or
  ended with the holding it defers or with the task.
- **Why first, and alone:** it is one rule in one place, needs nothing
  of 5 to 8, and ends the deadlock of 2 for every deferral an earlier
  build installed. Once 6 lands, it still covers deferrals until the
  holder's own end and until its delegates' ends.

## 5. A standing role's cadence and topics

Built before 6 withdraws the tools a role sets them with today, so no
role goes a week without its report's wake (the drafter, from the
review).

- **Its cadence is data.** Template 7 carries a role's cadence, the
  stock's Mondays at 06:00 UTC, weekly; `role start` may name another,
  and an Ask temper proposal changes a template's or a live role's, for
  a person to accept (the user, 2026-12-06). The core wakes the role at
  each turn of it with its own reason, `cadence`, in place of the timer
  the role sets today (`temper/docs/design/domain/agent/standing.md`, 8).
- **Its topics are named at its making.** `role start` and template 7
  name the forge topics a role hears, a porter's source among them, and
  the core keeps those subscriptions, as it keeps a goal's to its
  branch's landings. A role's findings arrive by its holdings and the
  findings topic as today (`temper/docs/design/domain/areas.md`, 5). Naming
  topics at a role's start is new: no design does it today.
- **Its next turn** is the first instant its cadence names after its
  last cadence wake, which its record keeps, so a restart near the
  turn neither skips nor repeats it.
- **A live role at the cutover:** the build that installs cadences gives
  each live standing role its template's cadence, or the stock's, and
  removes each repeating timer the role holds in the same decision,
  since those timers are the weekly report's that the cadence now
  wakes: its last cadence wake is that timer's last firing, and a wake
  of it already queued is that turn's, so no role is woken twice. A
  one-shot timer ends at its instant. The topics a live role
  subscribed to itself stay as its named topics.
- **A role pinned to old words** (`jig/docs/design/domain/model.md`, 13): a
  cadence wake reaches a role whose charter revision has no part on
  `cadence` under the `timer` reason, which its parts know; and from
  this build a standing role's repeating timer is refused, `Refused:
  your weekly wake is your cadence; set no timer for it`, so a role
  told by its old words to set its report's timer can't wake twice.
- **A role's other timers go with 6:** "the subscriptions and timers for
  what comes next" are replaced by its cadence, its named topics, its
  holdings and the backstop's reminders.

## 6. Waits by construction

A *work agent* is any agent task made for work that ends: a chat, a
goal, a coordinator or designer, a change's implementer or reviewer. A
standing role is 5's.

- **Park is the one waiting act.** `wait`, and a `finish` that parks,
  name nothing to wait for. jig's waits record says what the task waits
  for, from what it holds (`temper/docs/design/draft/bounded-waits.md`, 3).
- **Each act that makes work installs its wake:**

  | Act | Wake it installs | Today |
  |---|---|---|
  | delegate a task | its result, as the wake policy says | the same |
  | delegate a person task, a question to a person | its result always wakes its requester and is relayed to its live run, whatever the policy says of results: it is an answer | a policy of `each` wakes on it, as standing roles' does; a coordinator's `last_or_failure` doesn't while other delegates live, so its charter tells it to `subscribe` |
  | ask a question | its answer | the same |
  | defer a question a change asked, whose answer waits on a task the change's `after` names | the deferral until that task's end | the coordinator's charter tells the run to `subscribe` to the dependency |
  | be routed a finding | none at the goal: the finding waits for the goal (8) | a holding, reminded until settled or deferred |
  | start a goal's first change | the core's subscription to its branch's landings | the same, as the goal's charter says |
  | mark a delegate `wake` (below) | its result, whatever the policy says | the run `subscribe`s to the delegate |

- **The `wake` mark.** Which of its own work's results wake it is the
  agent's choice, made as freely as it schedules that work (the user,
  2026-12-06):
  - *Set and cleared* when the delegate is made, by `start`'s,
    `change`'s and `delegate`'s `wake` member, or on a live one by
    `amend`, at any time.
  - *Forced at the delegate's end:* when a marked delegate ends, its
    result is recorded as forced in that decision, kept with the result
    as the delegate leaves the requester's live list. A forced result
    is offered to the requester's live run through the ordinary offer
    fence, or wakes it parked, whatever its policy, `never` and
    `last_or_failure` included (`jig/docs/design/domain/tasks/messages.md`,
    3). Until a fence takes it, it is awaited: the task is due for it,
    no closer is made and no *nothing left to await* is judged, also
    across a restore.
  - *Rejudged by `amend`:* marking a delegate already ended whose result
    no fence has taken forces it then; clearing the mark of a live one
    leaves its result to the policy.
  - *The stuck walk* (`jig/docs/design/domain/tasks/stuck.md`, 2)
    follows a marked delegate as it follows one its policy selects.
  - *A finish's own cancellations stay silent:* delegates a finish
    cancels wake nothing, marked or not.

  It names only the agent's own delegate, so it adds nothing to wait
  for beyond the delegate itself.
- **What a deferral may name** (`jig/docs/design/domain/tasks/deferrals.md`,
  3): `{"answer": Q}`, Q a question the holder asked, as now; `{"task": T}`,
  T the holder itself, one of its delegates, or a task the deferred
  question's asker names in its `after`, checked once at admission, by
  the watch's own checks as now (a live target, read access, room for
  the subscription and its notice, and no circle). An amendment that
  later drops T from the asker's `after` leaves the deferral to its
  ordinary end. `{"at": TIME}` goes, and a `task` outside those is
  refused, `Refused: until task T: T is not part of this task's work`.
- **The subscribe family leaves every agent.** `subscribe`,
  `unsubscribe` and `subscribe_forge` are declared to no charter
  (`jig/docs/design/domain/engine/executors-tools.md`, 1), and the stock's
  policy stops granting them to a project's people
  (`temper/docs/design/protocol/configuration/stock-settings.md`, 1). jig keeps
  the operations for procedures and the application's root, a standing
  procedure subscribed to a topic among them
  (`jig/docs/design/domain/model.md`, 7.3), and declares them to no agent of
  any application, since 3 is jig's rule (the user, 2026-12-06).
- **The cutover,** in the build that lands 6:
  - *The host tools' contract* takes its next version, 27 on this
    draft's base, or the next after any landed meanwhile
    (`temper/docs/design/protocol/wires.md`, 7): `message`'s and
    `finding`'s `until` lose `at`; `start`, `change`, `delegate` and
    `amend` gain `wake`; no charter declares the subscribe family; each
    kept declaration that changes gets its adapter, as every version's
    does. A goal that adds an act, as 8's `finding return`, takes a
    version of its own. An attempt on an older contract that calls
    `subscribe`, `unsubscribe` or `subscribe_forge`, or defers until
    `at`, is answered with the act that replaces it: `Refused: no agent
    subscribes or names a time. A delegate's result you must hear: mark
    it wake with amend. A question you can't answer yet: defer it until
    an answer you asked for or a task of your work. What else your work
    brings reaches you by itself`.
  - *Pinned charters:* a live task keeps the charter revision it was
    made in until it moves (`jig/docs/design/domain/model.md`, 13), so a run
    told by its old words to subscribe learns from that refusal at its
    first call.
  - *What live tasks hold:* a work agent's task watches end with their
    targets, its timers at their instant or six hours, as before. Its
    topic subscriptions are reconciled in the cutover's first decision:
    the store keeps no mark of who made one, so each a work agent holds
    is kept where its live work requires it (a goal's branch landings,
    the findings topic of a finding's holder, a work item's topic) and
    removed otherwise; a row the core would make is kept, whoever made
    it. A standing role's were settled by 5.
  - *The `at` variant* of a stored deferral is an enum variant, which
    the tombstone rule doesn't cover
    (`skein/docs/design/data/codec/README.md`, 3): it stays in jig's tasks
    store and temper's client layout, admission refusing a new one.
    Every `at` deferral has ended six hours after the cutover; a later
    change, once dev.fabrig.ai has run that long past it, removes the
    variant with a written store job
    (`jig/docs/design/protocol/store/layouts.md`, 6) and the client layout's
    converter.

## 7. Findings closed by proof

- **Its proof is recorded when it is filed,** never derived from a
  claim:

  | Proof | Default for | What proves it | Evidence kept |
  |---|---|---|---|
  | `runs` | `red`, `flake` | a red: an enumerated judged run of its tier fails none of its ids again, as now (`temper/docs/design/domain/red-findings.md`, 6); a flake: the loop below | the run, or the loop's trials |
  | `test` | `qa`, `review` | the first judged run, of the gate's checks or of a tier, on a revision holding the claim's integration, whose enumeration holds the test and whose failures don't: positive evidence that it ran and passed, its enumeration listing what ran and its report what failed (`temper/docs/design/domain/after-landing-runs.md`, 3), never a run that merely failed nothing | the run and the test |
  | `person` | `feedback` | a person's acceptance, asked in Needs you whether the claim's landing fixes it: the finding's filer where a person filed it, else its project's owners | the person and when |

  The filer, or triage, may set `person` for a `qa` or `review`
  finding, or `test` for `feedback`, with why in a line; a red or flake
  keeps `runs` (the drafter).
- **A claim** is a change's `Fixes-finding: n` line, in a commit's
  trailers or its pull request's body, in any member repository, or
  `Fixes #n` in the home (`temper/docs/design/domain/findings.md`, 7), the same
  finding named twice counting once, and at most 8 findings a change,
  as the landing log keeps them today
  (`temper/crates/temper-engine-domain-forge/src/landing_log.rs`): a ninth
  is refused at delivery. A `test` finding's claim names its test,
  `Finding-test: n TEST`, TEST the test's full id, in a member
  repository whose gate or tiers run it. Delivery refuses a claim that
  lacks what the finding's proof needs, names a test the change's head
  doesn't list or no gate or tier of its repository runs, or names two
  different tests for one finding across its commits and body. Its reviewer judges whether the test
  reproduces the finding; no run checks that it failed before the fix
  (the user, 2026-12-06).
- **A claim has two landings:** its *change*, the change that carries it,
  landed into its goal's branch, or into the base for a change of no
  goal; and its *integration*, the landing into the base that carries
  that change, a goal's landing collecting its members' claims as the
  landing log keeps its members' named findings
  (`temper/docs/design/domain/red-findings.md`, 6). The first is what a goal's
  acceptance reads (8); the second is what the proof waits for. A
  finding keeps one current claim: a later claim's landing replaces an
  earlier one, and a run, a trial or an answer for a claim no longer
  current changes nothing. Each enclosing landing, a goal's into its
  milestone's branch and that into the base, carries its members'
  claims on, so the integration is the landing into the base, however
  many squashes lie between.
- **A revert ends a claim:** a landing one of whose members reverts the
  claim's change, by git's own `This reverts commit SHA` line naming its
  commit, removes the claim; a `claimed` finding goes back `new` to its
  owner, why `its claim was reverted by #M`. A finding already closed
  stays closed: its failure again is filed anew, as a red's is
  (`temper/docs/design/domain/red-findings.md`, 6).
- **Its states,** moved by events alone: `new`; `routed` by triage;
  `claimed` once the claim's integration lands; closed once proved. A
  proof that fails sends it back `new` to its owner with that evidence,
  as `temper/docs/design/domain/red-repairs.md`, 5.3 sends a red back today.
  `backlog` and `dropped` stay triage's. A red is still cleared by any
  run that passes its tests, with or without a claim, and its clearing
  stays apart from its triage state
  (`temper/docs/design/domain/red-findings.md`, 6).
- **Every proof ends, each outcome with an owner:**

  | Outcome | Then |
  |---|---|
  | the named test absent from the run's enumeration | back `new` to its owner: `its test TEST is not in TIER run N` |
  | its tier removed | back `new` to its owner: `its tier TIER is gone` |
  | a run that enumerates nothing (a many run) | the next enumerated judged run judges it (`temper/docs/design/domain/red-repairs.md`, 5.2), as a red waits today |
  | a person's acceptance unanswered | in that person's Needs you, raised to the project's owners after six hours, as an unheard holding is (`temper/docs/design/domain/finding-holdings.md`, 8), then the owners' to answer, as any raised item is |
  | the person answers no | back `new` to its owner, the answer's words as why |

- **A flake's loop.** Its count follows from its rate (the user,
  2026-12-06):
  - *Its rate:* its runs failed over its opportunities, counted from its
    filing until its claim's integration lands, then frozen. An
    opportunity is an enumerated judged run of its tier, or for a flake
    seen at a delivery check (`temper/docs/design/domain/forge/reds.md`,
    5.8) a run of that check's job, in which every one of its ids ran;
    it failed where any of them failed. With no opportunity counted, its
    rate is unknown and its proof becomes a person's acceptance.
  - *Its count:* the fewest clean trials a flake of that rate passes by
    luck less than 5% of the time, 29 for one failing one run in ten, 8
    for one in three. A fixed count would prove little: a one-in-ten
    flake passes three in a row by luck 73% of the time.
  - *Its job:* pinned to the first cleared revision of the base holding
    the claim's integration, it runs the flake's ids alone, a fresh
    process each trial, within the wall limit of the tier its tests
    belong to, its CPU counted in that tier's budget, or the check's
    layer's for a delivery check's flake (`tools/tiers/budgets.md`, 3). Its
    pinned revision, its trials passed and the CPU it has spent are kept
    on the finding's record, so a restart resumes them.
  - *Its outcomes:* a failed trial sends the finding back `new` with that
    trial's log; the count reached closes it; a budget or revision it
    can't use waits for the next cleared revision once, then the proof
    becomes a person's acceptance.
- **Read back from the forge,** where a finding has an issue, once issues
  are built (`temper/docs/design/domain/findings.status.md`): temper writes
  `state:claimed` as it writes the other states. A person's `state:`
  label moving a finding into or out of `claimed` is written back, since
  only events move it; a person closing the issue is a drop, as today,
  but for a close in the minute after a landing that names it, the
  keyword's, which is reopened with a comment saying it closes once
  proved (`temper/docs/design/domain/findings.md`, 3 and 7). A person
  reopening a proved finding's issue makes it `new` again, as a
  reopened issue does today, its proof kept as history. The proof's
  evidence is kept on the record, and commented on the issue where
  there is one.
- **Triage stays judgement:** hand on, route, a new goal, backlog,
  repair, blame, escalate, and a drop with its reason, which no check
  can make: "won't fix" and "not a bug" are decisions (the user,
  2026-12-06).
- **The triager's "not now"** is the backlog, or a deferral until an
  answer it asked for. The instant goes (6), and with it "grouping with
  2/162 and 2/163" as a deferral: a group is routed together, or waits
  in the backlog.

## 8. A routed finding is part of its goal's acceptance

- **No holding at a goal.** A finding routed to a goal, by `route`, by
  `repair`, by a goal made for it, or filed under `wait: cleared`,
  starts no holding there
  (`temper/docs/design/domain/finding-holdings.md`, 3). It is listed in the
  goal's brief as work the goal accepted, "Findings you fix", with its
  kind, title and proof, not under *What you hold*, the section's own
  words saying how to meet the check: claim each with a change that
  names it, and its test where its proof needs one, or return it with
  why. So a goal pinned to a charter revision older than the check
  learns it from its brief. Nothing reminds the goal of it or asks it
  to settle or defer it.
- **Returned, not handed on.** `finding return`, the goal's act on a
  finding routed to it, with why in a line, sends it back `new` to its
  owner by the ownership rule (`temper/docs/design/domain/areas.md`, 4),
  whether or not it has an area; `finding hand` needs an area and stays
  triage's. It is refused for a finding not routed to the caller.
- **The acceptance check is the closer's,** made where the closer reads
  afresh before its land step and before it reports, on the head it
  would land, also where the close job is skipped
  (`temper/docs/design/domain/forge/branches-closer.md`, 1). It passes when
  each finding routed to the goal at that moment has a claim whose
  change that head holds, not reverted (7), or has been returned; a red
  already cleared (`temper/docs/design/domain/red-findings.md`, 6) needs
  neither, whatever its triage state. The set it accepted is kept with
  the head it checked: a land step that takes a new head
  (`temper/docs/design/domain/forge/change/drift.md`, 1) checks again. A
  failed check holds the closer, its words naming each finding left,
  and escalates to the goal as the closer's holds do. It is checked
  again when new work lands, as the closer reads afresh now, and when a
  routed finding is returned or its routing changes, a write that moves
  no branch. A person's release of the hold lands without it, each
  finding left going back `new` to its owner, why `goal G landed
  without it` (the drafter).
- **The set is fenced at the land step.** A finding routed to the goal
  after its closer's land step is made is not in that landing's check.
  A red is then judged at the goal's end as today
  (`temper/docs/design/domain/red-repairs.md`, 5), a red filed under `wait:
  cleared` after the branch landed reaching the goal while it lives, its
  repair going into the base as the goal's charter says; any other kind
  goes back `new` to its owner at the goal's end, why `routed after goal
  G's landing`.
- **The goal never waits for the proof.** Proof comes after landing and
  is the finding's own wait. A failed proof sends the finding back to
  its owner, as 7 says, not to the ended goal.
- **One edge, one direction:** the finding waits for the goal's
  landing, and nothing at the goal waits for the finding. The circle of
  2 cannot form, with or without 4.

## 9. Charters

Each charter's words change with the act they describe, in two steps
(the user, 2026-12-06):

- **With the code:** a goal that removes, renames or adds something a
  charter's agent must use (a tool, a member, a part's `on:` reason, an
  act a check now demands) changes those words in the same change, as
  little as keeps them true, so no charter tells an agent to call what
  it no longer has, and no goal meets a check its charter doesn't
  teach. This covers the stock charters and the project's own,
  `.temper/charters/goal.md` among them, which names `subscribe` today; a
  change to `.temper/` takes the owners' sign-off
  (`temper/docs/design/domain/forge/temper-dir.md`, 5).
- **After the work lands:** the rest of this section, the words' flow and
  the new guidance, is written by chat 36813, which wrote this draft,
  as one landing the user approves, with 11's check that no charter
  names `subscribe` or a timer.

What changes:

- **The goal's** (`temper/crates/temper-engine-service-stock/charters/goal.md`):
  no "Then `subscribe` to it" for a person task (6); a line for
  findings: fix each routed finding with a change that claims it, and
  its test where its proof needs one, or return it with why; the
  closer checks it (8).
- **The coordinator's** (`temper/crates/temper-engine-service-stock/charters/coordinator.md`):
  "If refused, `subscribe` to the dependency" becomes: defer the
  question until the dependency's end.
- **The designer's** (`temper/crates/temper-engine-service-stock/charters/designer.md`):
  "read the tree for state or `subscribe` to the change" and
  "`subscribe` and go on with independent work" become: mark the
  change `wake` and go on (6).
- **The standing roles'** (`temper/crates/temper-engine-service-stock/src/stock/role.md`,
  `temper/crates/temper-engine-service-stock/src/stock/porter.md`,
  `temper/crates/temper-engine-service-stock/src/stock/prover.md`,
  `temper/crates/temper-engine-service-stock/src/stock/triager.md`):
  "Subscribe to what concerns your work and set your timers", the
  weekly timer and "Set the subscriptions and timers for what comes
  next" go; a person task's result reaches the role by itself; the
  weekly report is woken by the role's cadence (5), and each part's
  `on:` line names `cadence`, a check of its words allowing the legacy
  `timer` reason while a restored timer can still wake a role.
- **The triager's,** besides: a finding is settled by one act, or
  deferred until an answer the triager asked for; the instant and the
  grouping deferral go (7).

## 10. The store and the wires

Each member is added with a default
(`skein/docs/design/data/codec/README.md`, 3) unless it says otherwise.

- **jig's task record:** a delegate's `wake` mark, `false`; a result's
  forced flag, `false` (6).
- **A standing role:** its cadence and its named topics, on template 7's
  shape, `role start` and the role's record, the stock's cadence the
  default (5).
- **A finding's record:** its proof, `runs`, `test` or `person`, set at
  filing, read as its kind's default where absent; its claim, the
  change's and the integration's landings and the test where its proof
  needs one; a flake's frozen rate and its loop's trials passed; its
  proof's evidence (the run, the trials, or the person and the
  instant); the `claimed` state, an added variant of its state.
- **The host tools' contract,** as 6's cutover says.
- **A deferral's `at`,** as 6's cutover says.

## 11. How it's tested

- **4:** jig's tasks world: a closer-ended task holding a connector's
  holding deferred until an instant, nothing else live, has its closer
  made at its park, the deferral staying installed until the task
  ends, its owner told `ended` once; the same across a restore; and, as
  controls, a deferred question and a run's own timer each still
  holding the closer off. temper's engine world: a goal holding a
  routed finding deferred until an instant closes and lands.
- **5:** temper's engine world: a role started from template 7 woken
  by its cadence with no timer of its own; a role started with a named
  topic hearing its news; a role live at the cutover holding a weekly
  timer woken once, by its cadence alone; a role pinned to a charter
  revision with no `cadence` part, whose Now names no timer, woken under
  `timer` by its cadence and refused a new weekly timer.
- **6:** jig's tasks world: a deferral `until` an instant, or a task
  outside the holder's work, refused with its words; one until a
  delegate's end, the holder's own end or an `after` task admitted; a
  person task's result waking a coordinator whose policy is
  `last_or_failure` while other delegates live; a delegate marked
  `wake`, at its making or by `amend`, its result relayed to the
  requester's live run and waking it parked while other delegates
  live, and an unmarked one's not; a marked last success racing its
  requester's park, and the same across a restore, offered before any
  closer is made; a marked non-last delegate under `never` waking its
  requester; a finish's cancelled marked delegate waking nothing; the
  stuck walk following a marked delegate. temper's: an old contract's
  `subscribe` refused with the cutover's words; a restored goal holding
  its branch's landings topic, made by the core, and a topic it
  subscribed to itself, keeping the first and losing the second at the
  cutover.
- **7:** temper's forge world: a `qa` finding claimed with a test,
  `claimed` at its integration and closed by the first enumerated run
  reporting that test passed; the same failing, and the same with the
  test absent from the run, each sent back `new` with its why; a claim
  lacking its test, or naming nine findings, refused at delivery; a
  revert of the claim's change sending a `claimed` finding back; a
  person's acceptance closing a `person` finding, and its silence
  raised after six hours; a flake claimed, its rate frozen at the
  integration, its loop run to its count and closing it, a failed trial
  sending it back, and its trials resumed across a restore.
- **8:** temper's forge world: a goal's closer held with a routed
  finding unclaimed, the escalation naming it; landing once a change
  claims it, or once the goal returns it, with no branch moved; a
  person's release landing without it and sending it back; a finding
  routed after the land step judged at the goal's end; the goal's brief
  listing it under "Findings you fix" with how to meet the check, and
  no holding started; a cleared red routed to it needing no claim; a
  land step taking a new head checking again.
- **9, after the milestone:** temper's stock tests: no stock charter, and
  not `.temper/charters/`, declares the subscribe family or tells an
  agent to subscribe or set a timer, a part's `on:` line allowed the
  legacy `timer` reason.

## 12. The other drafts

Each of these says, where this draft narrows it, that it is narrowed
here:

- `temper/docs/design/draft/deferred-questions.md`, 4, 9 and 10: no
  deferral until an instant, and none until a task outside the
  holder's work.
- `temper/docs/design/draft/hint-backstop.md`, 3, 5, 10 and 13: no holding of
  a finding at a goal, and no deferral until an instant.
- `temper/docs/design/draft/bounded-waits.md`, 5.1 and 6.3: no timer set by
  a run, and no watch of a task outside the holder's work, its
  `after`-named tasks and read-authorized dependencies standing.
- `temper/docs/design/draft/standing-roles.md`, 2 and 7: a role's weekly
  wake is its cadence, not its timer.
- `temper/docs/design/draft/goal-as-designer.md`, 7: a designer's result
  wakes its goal by the `wake` mark, not a subscription.
- `temper/docs/design/draft/fuzzy-campaigns.md`, 7: a finding a campaign
  files is closed by its proof, not by a landing that names it.

## 13. Open questions

1. **A short history overstates a flake's rate.** A flake seen once in
   its first two runs reads as one in two, and asks for 5 clean trials
   where its long-run rate might ask for 29. Recommendation: count from
   the rate's lower bound at 95% confidence (Wilson's interval), which
   asks for more trials the shorter the history, with no new figure.
   Alternative: a least number of opportunities before a rate counts,
   a person's acceptance until then, that number a figure the user
   sets.
