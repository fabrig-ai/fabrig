# waits-and-proofs: agents judge; mechanics keep time, watch and prove

Draft, 2026-12-06, on the user's word, from chat 36813. Goal 36520 had
fixed a failing test, then deferred its finding with a six-hour timer.
That timer held off the closer that would have landed the fix, so each
waited for the other. Behind that deadlock are two gaps. An agent may
choose its own waits: an instant, any task it reads, any topic. And a
finding is closed by an agent's act or an unchecked claim, except a red.
This draft makes time, attention and proof mechanics, and leaves agents
the judgement alone. It narrows what `deferred-questions.md`, 4 and
`hint-backstop.md`, 5 let a deferral wait for: no instant, and no task
outside the holder's own work.

## 1. In one page

1. **The rule** (3). Mechanics are code, judgement is an LLM's
   (`jig/docs/design/domain/model.md`, 1), extended: time, attention and
   proof are mechanics. No agent sets a timer, picks a source to hear or
   polls. No agent opens, moves or closes a record of outcome by hand;
   it judges: routes, hands on, claims a fix, drops with a reason. A
   change outside the deployment that has no event of its own reaches
   work through a connector's mechanical poll, never an agent told to
   look again later.
2. **First, alone: a deferral holds no closer off** (4). What a
   holding's deferral installs is never awaited for its holder's
   closer, as the holding itself isn't. This ends 36520's deadlock
   whatever else lands.
3. **Waits by construction** (5). A work agent's one waiting act is to
   park. What wakes it is installed by the acts that make its work:
   delegating, asking, a person task, a finding routed to it. Which of
   its own delegates' results wake it, it marks `wake` as freely as it
   schedules them. The subscribe family and the instant leave every
   agent, and a deferral names only the holder's own work.
4. **Time belongs to the mechanics** (6): jig's backstops, a cadence a
   person set as data (a standing role's weekly wake), and a connector's
   poll.
5. **Findings closed by proof** (7). Each finding carries a proof fixed
   by its kind when it is filed. A change claims it, and a mechanical
   run or a person's acceptance proves it after landing. Its state moves
   by events alone. Triage stays judgement, and so does a drop.
6. **A routed finding is part of its goal's acceptance** (8). A goal
   holds no finding to settle or defer. Its close needs each routed
   finding claimed or handed back, and it never waits for the proof.
7. **Charters** (9), **the store and the wires** (10), **how it's
   tested** (11).

## 2. Where it starts

| What happened | Why | Section |
|---|---|---|
| 12-06 08:53Z: change 36521 of goal 36520, "Pin Ask chat's start defaults", merged into the goal's branch (d4267a5416), fixing the test finding 2/276 names. Its note said nothing else was left | The goal was started from the user's answer to question 36513 | 8 |
| 08:54Z: the goal deferred finding 2/276 "until the goal lands in main" with a six-hour timer, ending 14:53Z, and parked | Its brief offered the routed finding as a holding to settle or defer (`jig/docs/design/domain/engine/briefs.md`, 1.5), and a deferral admits an instant (`jig/docs/design/domain/tasks/deferrals.md`, 3) | 4, 5, 8 |
| No closer was made and no landing started; main (194de48d2e, 12:03Z) still failed the test | A timer holds off a closer; the holding and a watch of the task's own end don't (`jig/docs/design/domain/tasks/lifecycle-endings.md`, 3). The finding waited for the landing, and the landing for the timer | 4 |
| A survey of the stock charters, 12-06 (9 names each file) | The goal's and the roles' tell their agents to `subscribe` to a person task they ask; the coordinator's, to a dependency that blocks an answer; the designer's, to a change; the standing role's sets a weekly timer; the role, porter, prover and triager charters say "Subscribe to what concerns your work and set your timers"; the triager's defers findings until an instant | 5, 6, 9 |
| A survey of findings, 12-06 | A red is closed by a run that passes its tests (`../domain/red-findings.md`, 6). Every other kind closes on a `Fixes #n` or `Fixes-finding: n` claim once its landing is cleared, and nothing checks the fix (`../domain/findings.md`, 7) | 7 |

## 3. The rule

jig's `domain/model.md`, 1's bullet *Mechanics are code, judgement is
an LLM's* gains this, in a section of its own in that document:

- **Time is the mechanics'.** Every instant that moves work is one of:
  - a backstop jig keeps: a question's bound and pass-up, a reminder's
    pace, the six-hour raise, a deadline, a budget's period, a stall;
  - a cadence a party set as data: a recurring task's period, a
    standing role's wake (6);
  - a connector's poll (below).

  No agent names an instant or a period (the user, 2026-12-06: "those
  owners are never agents, they are mechanics").
- **Attention is the mechanics'.** What an agent hears follows from what
  its task holds and is: its delegates, its questions, its
  dependencies, its holdings, its proposals and escalations, and the
  topics its work item carries. An agent names no source to hear: no
  task outside that, no topic, no timer. Which of its own work's
  results wake it is its own choice, made as freely as it schedules
  that work (5).
- **The outside world is a connector's.** A change outside the deployment
  with no event of its own, such as a third-party release, reaches
  work as news from a connector's poll: a procedure that reads the
  system at a period the connector declares, keeps the last value it
  read, and turns a difference into news on a topic. Whoever builds a
  feature that tracks such a thing builds its poll; no agent is told to
  look again later. temper has none today.
- **Records of outcome move by events.** A finding, a landing or a
  verdict moves by what the mechanics observe: a filing, a landing, a
  run, a person's acceptance. An agent's acts on one are judgements: route,
  hand on, put in the backlog, drop with a reason, claim a fix.

*Why:* an agent's timer is a guess, or a poll for an event no one
modelled. Either way the work then waits on the guess rather than on
what happened, and a guess can hold off the very thing it waits for, as
2 shows. A mechanical wait is tested, bounded by jig and shown in the
waits record (`bounded-waits.md`, 3).

## 4. First: a deferral holds no closer off

- **The rule,** in `jig/docs/design/domain/tasks/lifecycle-endings.md`,
  3, beside *A connector's holding does not hold it off* and *Nor does
  a watch of its own end*: **nor does what a deferral installs.** A
  deferral's watch or timer (`jig/docs/design/domain/tasks/deferrals.md`,
  3) is not awaited for its holder's closer. What it defers is awaited
  as itself: a question the task holds still holds the closer off, a
  connector's holding still doesn't. The watch or timer stays installed
  while the closer runs, and ends with the task.
- **Why first, and alone:** it is one rule in one place, it needs none
  of 5 to 8, and it ends the deadlock of 2 for any deferral an earlier
  build installed. Once 5 lands, a deferral can name only the holder's
  own work, which the closer already awaits or which its end meets, so
  the rule then changes nothing; it stays as the statement of why.
- **Checked:** in jig's tasks world, a task its closer ends, holding a
  connector's holding deferred until an instant and nothing else live,
  parks and has its closer made at that park; the holding ends with the
  task, its owner told `ended` once. In temper's engine world, a goal
  holding a routed finding deferred until an instant closes and lands.

## 5. Waits by construction

A *work agent* is any agent task made for work that ends: a chat, a
goal, a coordinator or designer, a change's implementer or reviewer. A
standing role is 6's.

- **Park is the one waiting act.** `wait`, and a `finish` that parks,
  name nothing to wait for. jig's waits record says what the task waits
  for, from what it holds (`bounded-waits.md`, 3).
- **Each act that makes work installs its wake:**

  | Act | Wake it installs | Today |
  |---|---|---|
  | delegate a task | its result, as the wake policy says | the same |
  | delegate a person task, a question to a person | its result always wakes its requester, whatever the policy says of results: it is an answer | the charter tells the run to `subscribe` to it |
  | ask a question | its answer | the same |
  | defer a question a change asked, whose answer waits on a task the change's `after` names | the deferral until that task's end | the coordinator's charter tells the run to `subscribe` to the dependency |
  | be routed a finding | none at the goal: the finding waits for the goal (8) | a holding, reminded until settled or deferred |
  | be made a goal | the core's subscription to its branch's landings | the same, as the goal's charter says |
  | mark a delegate `wake` (below) | its result, whatever the policy says | the run `subscribe`s to the delegate |

- **Which of its own work's results wake it is the agent's choice,** made
  as freely as it schedules that work (the user, 2026-12-06). A
  delegate marked `wake` has its result relayed to its requester's live
  run, and wakes the requester when parked, whatever the requester's
  policy says of results, `last_or_failure` included
  (`jig/docs/design/domain/tasks/messages.md`, 3). The mark is set when
  the delegate is made (`start`'s, `change`'s and `delegate`'s `wake`
  member) or on a live one by `amend`, and cleared the same way, at any
  time. It names only the agent's own delegate, so it adds nothing
  awaited beyond the delegate itself: no closer and no *nothing left to
  await* changes for it.
  - *Why on the delegate, not on `wait`:* a designer's session ends for
    good when it parks
    (`temper/crates/temper-engine-service-stock/charters/designer.md`),
    so it never waits while its design is unfinished. It marks the
    change it must see and goes on designing; the mark serves the
    coordinator's later runs too.
  - *Why not on `deliver`:* naming the change a design delivery follows
    would fix the plan of wakes when the delivery is written, where the
    mark can be set or cleared as the design unfolds.
  - *When it is needed:* most uncertainty reaches the designer by
    itself, as a question from the implementer told "check X first and
    ask if it doesn't hold", or as a failure. The mark is for the rest:
    the next design depends on how one change came out, while other
    changes are still live.

- **What a deferral may name** (`jig/docs/design/domain/tasks/deferrals.md`,
  3): `{"answer": Q}`, Q a question the holder asked, as now; `{"task": T}`,
  T the holder itself, one of its delegates, or a task the deferred
  question's asker names in its `after`. `{"at": TIME}` goes, and a
  `task` outside those is refused, `Refused: until task T: T is not
  part of this task's work`.
- **The subscribe family leaves every agent.** `subscribe`,
  `unsubscribe` and `subscribe_forge` are declared to no charter
  (`jig/docs/design/domain/engine/executors-tools.md`, 1), and the stock's policy
  stops granting them to a project's people
  (`../protocol/configuration/stock-settings.md`, 1). jig keeps the
  operations for procedures and the application's root, a standing
  procedure subscribed to a topic among them
  (`jig/docs/design/domain/model.md`, 7.3), and declares them to no
  agent of any application, since 3 is jig's rule (the user,
  2026-12-06).
- **What a live task already holds stays.** A restored task keeps its
  subscriptions and deferrals as the store holds them
  (`jig/docs/design/domain/tasks/messages.md`, 4); each ends as before,
  a timer at its instant or at its six hours. Only new ones are
  refused.

## 6. Time belongs to the mechanics

- **Backstops stay jig's,** unchanged: a question's bound, the stuck
  check, a holding's reminder and raise, a deadline, a budget's period,
  a proposal's stall.
- **A standing role's cadence is data.** Its weekly report's wake is a
  cadence template 7 carries, the stock's Mondays at 06:00 UTC, weekly;
  `role start` may name another, and an Ask temper proposal changes it
  for a person to accept (the user, 2026-12-06). The core wakes
  the role at each turn of it, with its own reason, in place of the
  timer the role's charter tells it to set today
  (`../domain/agent/standing.md`, 8). The rest of the roles' timers,
  "the subscriptions and timers for what comes next", go: a role hears
  what its areas and its work bring (5), and is reminded by the
  backstop.
- **A role's topics follow from its making.** The topics a role hears
  are named by its start or its template, or follow from its areas
  (`../domain/areas.md`, 5), and the core keeps the subscriptions, as it
  keeps a goal's to its branch's landings. A porter's source, for one,
  is named when the porter is started.
- **The outside world's poll is a connector's** (3). This draft builds
  none.

## 7. Findings closed by proof

- **Each finding's proof is fixed by its kind when it is filed:**

  | Kind | Its proof | Evidence kept |
  |---|---|---|
  | `red` | each of its tests passes in an enumerated judged run of its tier, as now (`../domain/red-findings.md`, 6) | the run |
  | `flake` | its tests pass, in a loop of its own tests after the claiming landing, as many runs in a row as make passing by luck less likely than 5% at its observed rate (below) | the runs |
  | `qa`, `review`, `feedback`, with a test | the test the claim names passes in the first judged run of its tier whose range holds the claiming landing | the run and the test |
  | any kind, no test can show it | a person's acceptance: the finding's filer where a person filed it, else its project's owners, asked in Needs you whether the claiming landing fixes it | the person and when |

- **A flake's count** follows from its rate, the times its finding
  counts it seen over the enumerated runs of its tier since it was
  filed: the fewest clean runs that a flake of that rate passes by luck
  less than 5% of the time (the user, 2026-12-06), 29 for one failing
  one run in ten, 8 for one in three. A fixed count would prove little:
  a one-in-ten flake passes three runs in a row by luck 73% of the
  time. The loop runs the flake's own tests alone, on the first cleared
  main holding the claiming landing, its cost counted in its tier's
  budget (`tools/tiers/budgets.md`); a count whose loop that budget
  can't hold is proved by a person's acceptance instead.
- **A claim** is a change's `Fixes-finding: n` trailer, in any member
  repository (`../domain/findings.md`, 7), or `Fixes #n` in the home;
  for a finding proved by a test, beside it, `Finding-test: n TEST`,
  TEST the test's full id. The delivery check refuses a claim of a
  test-proved finding that names no test, or a test the change's head
  doesn't list. Its reviewer judges whether the test reproduces the
  finding: that is judgement, and the reviewer's; no run checks that
  the test failed before the fix (the user, 2026-12-06).
- **Its states,** moved by events alone: `new`; `routed` by triage;
  `claimed` once a landing that claims it lands, the landing kept;
  closed once proved, its issue closed with a comment naming the
  evidence. A proof that fails sends it back `new` to its owner with
  that evidence, as `../domain/red-repairs.md`, 5.3 sends a red back
  today. `backlog` and `dropped` stay triage's. No agent claims,
  proves or closes a finding by any act but a change's claim.
- **A claim alone closes nothing.** Today a cleared landing closes a
  non-red finding it names (`../domain/findings.md`, 7); under this
  draft it makes the finding `claimed`, and the proof closes it.
- **Triage stays judgement:** hand on, route, a new goal, backlog,
  repair, blame, escalate, and a drop with its reason, which no check
  can make: "won't fix" and "not a bug" are decisions (the user,
  2026-12-06). A person closing the issue on the forge is a drop, as
  today (`../domain/findings.md`, 3).
- **The triager's "not now"** is the backlog, or a deferral until an
  answer it asked for. The instant goes (5), and with it "grouping with
  2/162 and 2/163" as a deferral: a group is routed together, or waits
  in the backlog.

## 8. A routed finding is part of its goal's acceptance

- **No holding at a goal.** A finding routed to a goal, by `route`, by
  `repair`, by a goal made for it, or filed under `wait: cleared`,
  starts no holding there (`../domain/finding-holdings.md`, 3). It is
  listed in the goal's brief as work the goal accepted, "Findings you
  fix", with its kind, title and the proof it needs, not under *What
  you hold*. Nothing reminds the goal of it and nothing asks it to
  settle or defer it.
- **The goal's close checks it.** A close is refused while a finding
  routed to the goal has neither a claim in a change landed into its
  branch nor a hand-back, `finding hand` to its owner with why. The
  refusal reaches the goal as its closer's escalation does
  (`../domain/forge/branches-closer.md`, 1), naming each finding left.
- **The goal never waits for the proof.** Proof comes after landing and
  is the finding's own wait. A failed proof sends the finding back to
  its owner, as 7 says, not to the ended goal.
- **One edge, one direction:** the finding waits for the goal's
  landing, and nothing at the goal waits for the finding. The circle of
  2 cannot form, with or without 4.

## 9. Charters

Each stock charter's words change with the act they describe, in two
steps (the user, 2026-12-06):

- **With the code:** a goal that removes or renames something a
  charter names (a tool, a member, a part's `on:` reason) changes those
  words in the same change, as little as keeps them true, so no charter
  ever tells an agent to call what it no longer has.
- **After the work lands:** the rest of this section, the words' flow
  and the new guidance (claiming a finding, handing one back, marking a
  change `wake`), is written by chat 36813, which wrote this draft, as
  one landing the user approves. 11's check that no charter names
  `subscribe` or a timer lands with it.

What changes:

- **The goal's** (`temper/crates/temper-engine-service-stock/charters/goal.md`): no "Then `subscribe` to
  it" for a person task (5); a line for findings: fix each routed
  finding with a change that claims it, and its test where its kind
  needs one, or hand it back with why; the close checks it.
- **The coordinator's** (`temper/crates/temper-engine-service-stock/charters/coordinator.md`): "If refused,
  `subscribe` to the dependency" becomes: defer the question until the
  dependency's end.
- **The designer's** (`temper/crates/temper-engine-service-stock/charters/designer.md`): "read the tree for state
  or `subscribe` to the change" and "`subscribe` and go on with
  independent work" become: mark the change `wake` and go on (5).
- **The standing roles'** (`temper/crates/temper-engine-service-stock/src/stock/role.md`,
  `temper/crates/temper-engine-service-stock/src/stock/porter.md`, `temper/crates/temper-engine-service-stock/src/stock/prover.md`,
  `temper/crates/temper-engine-service-stock/src/stock/triager.md`): "Subscribe to what concerns
  your work and set your timers", the weekly timer and "Set the
  subscriptions and timers for what comes next" go; a person task's
  result reaches the role by itself; the weekly report is woken by the
  role's cadence (6), and each part's `on:` line names that reason in
  place of `timer`.
- **The triager's,** besides: a finding is settled by one act, or
  deferred until an answer the triager asked for; the instant and the
  grouping deferral go (7).

## 10. The store and the wires

- **A finding's record** gains its claim (the landing, and the test where
  its kind needs one) and its proof's evidence (the run, or the person
  and the instant), each an added member with a default
  (`skein/docs/design/data/codec/README.md`, 3). Its proof's kind is
  derived from its kind and whether it has a test, never kept.
- **A deferral's `at`** stays readable in the store for deferrals an
  earlier build installed until dev.fabrig.ai has passed them, then
  goes with its tombstone; admission refuses a new one.
- **The host tools' contract** moves to a new version: `message`'s and
  `finding`'s `until` lose `at`, and no charter declares the subscribe
  family (`../domain/agent/declarations.md`, 1).
- **A delegate's `wake` mark** is an added member of jig's task record,
  `false` by default, kept and restored with it; `start`, `change`,
  `delegate` and `amend` gain the member in the same contract version.
- **A standing role's cadence** is an added member of template 7's
  shape and of `role start`, with the stock's as its default.

## 11. How it's tested

- **4:** jig's tasks world and temper's engine world, as 4 says.
- **5:** jig's tasks world: a deferral `until` an instant, or a task
  outside the holder's work, refused with its words; one until a
  delegate's end, the holder's own end or an `after` task admitted; a
  person task's result waking a coordinator whose policy is
  `last_or_failure` while other delegates live; a delegate marked
  `wake`, at its making or by `amend`, its result relayed to the
  requester's live run and waking it parked while other delegates
  live, and an unmarked one's not; the mark leaving the closer's
  making unchanged. temper's
  stock tests: no charter declares the subscribe family, and no
  charter's words name `subscribe` or a timer.
- **6:** temper's engine world: a role started from template 7 woken
  by its cadence, with no timer of its own.
- **7:** temper's forge world: a `qa` finding claimed with a test,
  `claimed` at its landing and closed by the first judged run passing
  that test, its issue's comment naming the run; the same failing,
  sent back `new` with the run; a claim naming no test refused at
  delivery; a person's acceptance closing a finding with no test.
- **8:** temper's forge world: a goal's close refused with a routed
  finding unclaimed, the escalation naming it; accepted once a change
  claims it or the goal hands it back; the goal's brief listing it
  under "Findings you fix" and no holding started.

## 12. Open questions

None: the user settled the last four on 2026-12-06.
