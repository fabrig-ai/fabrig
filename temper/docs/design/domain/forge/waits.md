# A procedure's waits

Provisional, 2026-11-24, from `../../draft/bounded-waits.md`, 3.2, 4.1
and 4.2. How the forge connector's procedures, a change, a landing, a
goal's closer, an after-landing tier's run and a follow, report each wait their task is in to jig's core as the
record every task's wait is (`jig/docs/design/domain/engine/waits.md`,
6); the codes that name their steps and the things they wait on; each
wait's bound, its own clock or its kind's figure, and what happens at
it; and the bounds of the forge's work that runs in no procedure task of
its own, a goal branch's making and a release's cleanup.

## 1. In one page

- **The forge reports, the core lists** (2): after each step of a
  change, a landing or a closer, the forge tells the core the task's
  waits, at most four, and once for each such live task as it catches
  up after a start.
- **Behind an outage** (2): while its forge is in an outage, a wait on
  that forge has no bound and names the outage; when it ends, the wait's
  bound comes back, moved later by the outage's gap.
- **The fresh reads are waited on with a bound** (2): after a start, a
  change or a landing waiting on its repositories' fresh reads takes the
  step figure from the start, then holds, unless an outage is what holds
  the reads.
- **Codes name steps and things** (3): one table, which the client reads
  to name them.
- **A change's waits** (4) are its stall's: their bound is the instant
  the stall, its execution clock or its reads' count would hold it. A
  sign-off is the one wait that goes overdue rather than holding. An
  answer its relay holds is its wait even beside a live producer,
  naming what holds it. An answer held for message room, a train jig
  refused and a red change waiting for its repair have no clock of their
  own: each takes the step figure, then holds. A retry or a step due at
  once is a wake, not a bound. A question its relay asked is jig's wait,
  with its holder's deferral on it.
- **A landing's waits** (5) follow its step's wait
  (`../landing-waits.md`, 2): behind another task, its own gate's clock,
  or a wait on the forge bounded by the stall from its last advance.
- **A closer's waits** (6) take the step figure from its last step that
  advanced, then hold, an answer it holds for message room among them.
- **Room** (7): a waiter is behind the owners of what holds the room
  while one lives; behind owners that have all ended, it takes the room
  figure from the last end, then holds (P124).
- **A making and a release** (8) run for tasks whose waits the forge
  does not report; each keeps its bound in the forge and gives up, or
  fails, at it, a write in flight excepted.
- **At the bound** (9): one shape of words, and a hold keeps what any
  hold keeps; a write in flight is never given up.
- **Across a restart** (10): a change's and a sign-off's *since* are
  stored; the others start again at the start.
- **A tier's run's waits** (11) are the forge's alone, since it has no
  delegate: a read or a write takes the step figure, then holds; a wait
  for a runner holds at the runner wait, as its run's clock counts it;
  a run that runs has no bound, as the tier's design leaves it.
- **A follow's waits** (12): a read of its source takes the step
  figure, then holds; its wait for the source's next landing has no
  bound, as a standing role's news has none; its wait for its owner to
  start or skip a landing whose change ended goes overdue at the
  sign-off figure and holds nothing.

## 2. The report

- **Who reports:** the forge top, for each live task of five of its
  procedures: a change, a landing, a goal's closer, an after-landing
  tier's run (11) and a follow (12). A status reports none: it waits on
  a delegate, which jig computes, and its idle time is jig's `news`
  (`jig/docs/design/domain/engine/waits.md`, 4).
- **What:** at most four records, each of kind `step`, `room`, `turn` or
  `sign-off`, with its object, its *since* and its bound: its own
  clock's instant with what happens then, its kind's figure with what
  happens then, or none with its reason (jig's `waits.md`, 6). A task
  that waits on a live delegate (its agent, its gate's task, its
  prepare, its child change), on its agent's open question, or that is
  held, reports none of these: jig's `delegate`, `question` and `party`
  waits are its waits then (jig's `waits.md`, 4). The exceptions are
  an answer a change's or a closer's relay holds (4, 6), a change's ask
  for its owners' sign-off (4; `temper-dir.md`, 5.1), and a follow's
  wait for its owner (12). The task reports these while its delegate
  lives, and jig lists the report before the delegate's wait, so the
  task's line names it; held behind a dependency
  the change is kept for, its line names that `dependency` wait first,
  the same blocker (jig's `waits.md`, 4). The ask's own `party` wait, at
  the project's owners, names the same blocker as the change's
  `sign-off` wait, and a project's waits list the change's first, as
  they list a report beside a live delegate before that delegate's
  waits (jig's `client/domain/contract/reads.md`, 1.2, *A report beside
  a live delegate*), though the ask's bound, the person task's stall, is
  the nearer.
- **When:** after each step the top takes for the task, and after each
  event that moves one of its waits without a step: it joins or leaves
  the outbox's line, an entry holding its room settles or that entry's
  owner ends, its forge is lost or found again. And once for each live
  change, landing, closer, tier's run and follow as the forge's catching up begins
  (`catching-up.md`, 3), an empty report included, so the core's wait for
  one report per live procedure after a start ends (jig's `waits.md`,
  6). A report equal to the task's last changes nothing, so a read again
  that changes nothing keeps its wait's *since*.
- **A refusal** (jig's `procedures::Ask::WaitsRefused`) is a fault of the top's: it steps
  no procedure, and the worlds' checks find it
  (`../../testing/engine-checks.md`, 3.1).
- **The figures** are the core's own, `waits.step_ms`, `waits.room_ms`
  and `waits.sign_off_ms` (jig's `waits.md`, 5): the root gives the forge
  the same values it gives the core, so a bound the forge reports as its
  kind's figure is the instant at which the forge acts on it.
- **Behind an outage** (2026-11-29, `../../draft/bounded-waits.md`,
  4.1 and 4.3). A wait on the forge whose bound is a clock of its
  procedure's or its kind's figure is behind its forge's outage while
  that forge is in one (`keeping-up.md`, 5): a change's stall and its
  reads' count, a red change's and a refused train's step figure (4), a
  landing's wait on the forge and its own gate's run, a
  closer's step, a tier's run's step figure and its wait for a runner
  (11), a room wait past its holders' ends, the fresh reads
  below, and a making's and a release's bounds, which the forge reports
  to no one (8). While it lasts the wait has no bound, and nothing holds,
  gives up or fails at it. The forge reports it as kind `step`, its
  object the procedure's step and the forge (code 8), its *since* the
  later of the outage's start and the wait's own *since*, its bound none,
  behind an outage (jig's `waits.md`, 5). So every wait behind one
  outage shows that outage's age, and a long outage is seen in the waits
  view (the draft, 9) as one age, not as a hold on each task behind it.
  A wait behind a task, an operator's hold, one with no deadline, and a
  sign-off keep their records through it: no clock of the forge's bounds
  them.
- **An outage moves a bound by its gap.** When the outage ends, each
  wait behind it returns to its own record, its *since* as its procedure
  keeps it, its bound moved later by the outage's time after the wait's
  clock began (`keeping-up.md`, 5): a wait that had counted 20 minutes
  of a 30-minute figure before a two-hour outage holds 10 minutes after
  it ends. An outage's end is no advance, release or step: no clock
  starts afresh at it, and what a clock counted before the outage stays
  counted. A bound an outage moved is reported as its instant (`At`),
  never as a figure the core would count from the *since*, and the
  procedure's own timer moves with it. A task's deadline is jig's,
  moved by its worker's suspension alone (jig's
  `domain/tasks/lifecycle-holds.md`, 1): no outage moves it.
- **Waiting on the fresh reads** (2026-11-29, the draft, 4.1). After a
  start, a change or a landing whose step waits on its repositories'
  fresh reads, or the forge's (`catching-up.md`, 4), reports that wait:
  kind `step`, its object its step and the forge's fresh reads (code
  16), its *since* the start (`Domain.restore_started`), its bound the
  step figure from that *since*, moved by its forge's outages, *hold*.
  While its forge is in an outage the wait is behind it, as above;
  once the forge answers and the reads still don't come, it holds at its
  bound with 9's words. It ends as the reads come in, and the step's own
  wait follows. A release's cleanup and a making waiting on the fresh
  reads keep their own bounds (8), the same figure from the same start.

## 3. Codes

A procedure's step and the things it waits on are numbers on the record
(jig's `waits.md`, 3), the forge's own, carried by jig's client wire as
they are. Their table is temper's client vocabulary, kept once where the
engine and the client both reach it; the client names each code in a
task's lines (`task show`), and its JSON keeps the numbers. A code once
given keeps its meaning; a new one is added, never renumbered.

| Step | Code | Named |
|---|---|---|
| a change's state | 101 taking, 102 producing, 103 opening, 104 recreating, 105 reopening, 106 checking, 107 gating, 108 ready, 109 preparing, 110 cancelling gates, 111 queued, 112 first, 113 updating, 114 waiting for its producer, 115 resolving, 116 repairing, 117 landing, 118 landed, 119 red, 120 cleared, 121 uncleared, 122 judging | as its stall's words name the step (`change/stalls.md`, 3) |
| a landing's wait | 201 prefixes, 202 open, 203 close, 204 delete, 205 post, 206 run, 207 receipt, 208 merge, 209 record, 210 ancestry, 211 read, 212 ready, 213 judgement, 214 room, 215 read run, 216 read job state | as `../landing-waits.md`, 2, names the wait |
| a closer's step | 301 closing, 302 landing, 303 reporting, 304 making | `closing`, `landing`, `reporting`, `its goal branch's making` |
| a follow's step (12) | 401 reading, 402 watching, 403 owner | `reading its source`, `watching its source`, `waiting for its owner` |
| a tier's run's step (11) | 502 branch, 503 dispatching, 504 runner, 505 running, 506 report, 507 probing, 508 posting, 509 cleaning up | `making its branch`, `dispatching`, `waiting for a runner`, `running`, `reading its report`, `probing`, `posting its verdict`, `deleting its branch` |
| a chat's wait for its offer's end (`../copies/wake.md`, 5) | 601 landing | `its offer's landing` |

501 is given to no step: a tier's baseline is read before its run's
task is made (11).

| Thing | Code | Number | Named |
|---|---|---|---|
| an outbox entry | 1 | its entry number, with its writer as owner | `entry E of task T` |
| a task | 2 | its number | `task T` |
| a pull request | 3 | its number | `pull request #N` |
| a run | 4 | its run number | `run N` |
| a gate | 5 | its place among its repository's gates, from 0 | `gate N` |
| a role | 6 | its number | `role N` |
| a landing rule | 7 | its place in its scope, from 0 | `rule N` |
| a forge | 8 | its number | `forge N` |
| the forge's landings (`../landing-forming.md`, 3) | 9 | the deployment's `landings` | `the forge's N landings` |
| a landing's make jig refused (`../landing-forming.md`, 3) | 10 | the make's number | `landing L's make, refused by jig` |
| a branch's write record (`writes.md`, 6) | 11 | its entry capacity | `branch write record, room for N writes` |
| an admission order within that record (`writes.md`, 6) | 12 | its order | `branch write N` |
| an answer a relay holds (`change/notices.md`, 2) | 13 | the relay's question it answers, the one its sender answered | `held answer to question Q` |
| a relay's message room (`change/notices.md`, 1) | 14 | the relay's task | `message room of task T` |
| a refused train's next try (`../landing-forming.md`, 3) | 15 | its retry, a wall in nanoseconds | `next try at WALL`, WALL as ctl prints a wait's *since* |
| a forge's fresh reads after a start (2, *Waiting on the fresh reads*) | 16 | the forge's number | `forge N's fresh reads` |
| a person (12, a follow's owner) | 17 | their number | `person N` |
| the owners' sign-off of `.temper/` (`temper-dir.md`, 5) | 18 | its project's number | `the owners' sign-off of project P's .temper/` |
| a goal's acceptance at a head (`../finding-acceptance.md`, 6) | 19 | the head's first six bytes | `its goal's acceptance at HEAD`, HEAD 12 hex |
| an offer of a chat's copy (`../copies/offers.md`, 2) | 20 | its number | `offer K` |

A forge (8) names an outage's forge on a wait behind it (2, *Behind an
outage*), which the bound's reason says.

A code the client does not know is printed as its number. Code 15's
number is an instant, not a count: the client prints it as a time, and
its JSON keeps the number.

## 4. A change's waits

The first row that holds, in this order:

| While the change | Kind | Object: step and things | Since | Bound |
|---|---|---|---|---|
| is held | none | | | |
| holds an answer for its producer, repair or resolution whose record names its blocker (`change/notices.md`, 2) | `step` | its step; the held answer, then its blocker: the dependency, a task, or its message room; a record each held answer, oldest first, at most four | the blocker's *since* on the record | none: behind that dependency; for message room, the step figure from the later of that *since*, the stall's origin and the engine's start, *hold*: its next step, due at once (`change/questions.md`, 1, *Held for message room*), is a wake, not a bound |
| waits on its ask for its owners' sign-off (`temper-dir.md`, 5.1), under the queue or before it joins a turn | `sign-off` | its step; the owners' sign-off (code 18), then the ask, a task | the ask's opening, `owner_ask`'s | the sign-off figure, *overdue* |
| has a live agent, its agent's question open, or its gate's task live | none | | | |
| has its forge in an outage, at one of these rows below: the fresh reads, `room` past its holders' ends, or any other step whose bound is its own clock or the step figure | `step` (2, *Behind an outage*) | its step; the forge | the later of the outage's start and that row's *since* | none: behind an outage |
| waits on its repositories' fresh reads after a start (`catching-up.md`, 4: `step_verified`, `change_facts`, `goal_branch::base_wait`, a read session exempt until they are in) | `step` (2, *Waiting on the fresh reads*) | its step; the forge's fresh reads | the start | the step figure, moved by its forge's outages; *hold* |
| holds a place in the outbox's line | `room` (7) | | | |
| is at producing with a pending dependency | `step` | producing; each pending dependency, a task | the stall's origin | none: behind the first pending dependency |
| is short of a sign-off at its head: a covering rule's approval (`change/branch-path.md`, step 5), or the owners' sign-off of `.temper/` (`temper-dir.md`, 5) under the queue, or under the turn at gating | `sign-off` | its step; the rule, or the owners' sign-off (code 18), then each role that can still sign, at most three | the change's readiness (`Change.ready_since`); under the turn at gating, which it reaches before any readiness, the stall's origin (`Change.since`) | the sign-off figure, *overdue* |
| waits to land while the operator holds every landing (`../landing-settings.md`, 1.3) | `step` | its step | the stall's origin | none: an operator's hold |
| waits quietly for its turn, with no read of its own and no stall counting: queued behind the queue's first (`queues.md`), or ready under turn in no landing while its train's live landing holds it (`../landing-turn.md`, 2) | `step` | its step; that first change, or that landing, a task | the stall's origin | none: behind that task, whose own waits bound it |
| is ready under turn in no landing, its train free, while changes into its train settle in a cohort (`../landing-turn.md`, 2) | `step` | its step; each settling change, a task, by number, at most four | the stall's origin | none: behind the first settling change, whose next decision ends it |
| is ready under turn in no landing, its train refused by the forge's `landings` (`../landing-forming.md`, 3) | `room` | its step; the forge's landings, then the landings holding them, oldest first, at most three, each a task | the later of its train's refusal's *since* and the stall's origin | none: behind the oldest holder whose task lives, else behind the oldest holder, whose writes in flight settle within the forge client's bounds |
| is ready under turn in no landing, its train refused by jig (`../landing-forming.md`, 3) | `step` | its step; the refused make, then its train's next try at the refusal's retry | the later of its train's refusal's *since* and the stall's origin | the step figure from the later of that *since* and the engine's start, moved by its forge's outages; *hold*: the next try is a wake, not a bound; a make below its goal refused for what the goal holds holds it at once, with no wait (`../landing-forming.md`, 3, *Refused below its goal*) |
| is red, waiting for a repair's verdict (`../after-landing.md`, 6), with no task to name | `step` | its step | the stall's origin, which the step that turns it red sets | the step figure from the later of that *since* and the engine's start, moved by its forge's outages; *hold* |
| any other step | `step` | its step; what it waits on: its pending write's entry, its pull request, its CI's newest run where it knows one | the stall's origin, `Change.since`; where its reads' own count runs (`change/stalls.md`, 1), that count's start | the instant at which the change would be held if nothing moved: the stall, or at checking with a reading the earlier of the execution clock's bounds as the clock stands (`change/stalls.md`, 2.3), or its reads' count's end; *hold* |

- **At the bound** the change is held as its stall holds it, with its
  stall's words (`change/stalls.md`, 3 and 4): they name the step, the
  bound and what it waited on, and at checking what CI last showed. At
  the fresh reads' bound, WHAT is 9's.
- **At the step figure** (2026-11-30, the draft, 4.1 and 4.2): an
  answer held for message room, a train jig refused and a red change's
  wait have no clock of their own, so each takes the step figure, and
  at it the change is held as its stall holds it, its words 9's, WHAT
  the wait's there. What wakes the wait meanwhile, the step due at once
  for room, the train's next try at its retry, a judged run for red,
  is no bound and moves none. The figure counts from the row's
  *since*, or from the engine's start where that is later (10).
- **A held ready change** whose train jig refused leaves the train
  while held, as any held change leaves it (`../landing-turn.md`, 2),
  and a train left with no change waiting drops its refusal
  (`../landing-forming.md`, 3, *Cleared*). Its release sets the stall's
  origin, so its next wait counts afresh.
- **A held red change** keeps what a red change holds, its verification
  and its branch's hold, and takes the verdict that came meanwhile at
  the step after its release; cancelled while held, it ends landed and
  uncleared, as a cancelled red change does (`../after-landing.md`, 6).
- **A lost forge is an outage** (2026-11-29): the
  change reports its wait behind it, so jig's `news` never stands for
  it and a forge down past `news`'s figure holds no change.
- **A sign-off past its figure** holds nothing: the change stays out of
  the queue as its sign-off waits (`queues.md`), and the record, past its
  bound, is the overdue entry the views show (the draft, 9). A change
  short of a sign-off has no stall (`change/branch-path.md`, step 5).
  Its approval rows carry the same bound, the record's as jig's core
  lists it, its *since* floored (jig's `waits.md`, 5 and 7), so the card
  under Needs you is marked overdue past it as the waits view marks the
  record (`../../client/forge/records.md`, 12;
  `../../client/forge/README.md`, 4.1).
  A member waiting on its owners' ask reports the ask's
  `sign-off` wait, not its step's (2026-12-01,
  `../../draft/archive/owner-sign-off.md`, 4.5). Its *since* is stored, the
  ask's opening on the change's row, so a restart keeps it (10). Its
  object names what it waits for in words, the owners' sign-off by code
  18 as the wait without an ask does, then the ask by its task, so a
  line reads `sign-off at queued: the owners' sign-off of project P's
  .temper/, task T` (2026-12-01).
- **The owners' sign-off without an open ask** (2026-12-01) is no rule (`temper-dir.md`, 5),
  so its record names it by code 18 where a rule's names the rule, then
  the owner role, the one role that can sign it; short of both, the
  rule's comes first, then the owners' sign-off, then the roles, at most
  four things in all. Under the turn the change waits for it at gating,
  its head's gates passed, before it is ready, so its *since* is the
  stall's origin there, which its last advance at that head set and a
  fresh head or a release sets again; under the queue it waits out of
  the queue, ready, as a rule's approval does. The kind is the report's,
  made from the change's state each time the forge reports it, and
  nothing is stored for that wait but the *since* the row already keeps. A
  start finds it again once its first probe has judged the sign-off
  afresh (`temper-dir.md`, 4); until then the change reports the step
  it is at.
- **A question asked of its requester** (2026-11-30,
  `../../draft/deferred-questions.md`, 8): while the question the
  change's relay asked is open at its requester, or at a holder it
  passed up to, the change reports nothing for it: its live producer's
  row above holds. The change task's own `question` wait, or its `party`
  wait at a person, is jig's, and carries its holder's deferral (jig's
  `domain/engine/waits.md`, 2). jig lists it before any report and the
  producer's `delegate` wait (jig's `waits.md`, 4), so the change's
  line, `task show` and the waits read name what the goal waits for and
  why. `change show` prints the same deferral on the question's line
  (`../../client/ctl/areas-forges.md`, 1). The forge keeps no `step`
  wait for it, as the draft has it, because a deferral is its holder's
  act and sends the asker nothing (`jig/docs/design/domain/tasks/deferrals.md`,
  3), so no step of the change follows it to report one. And a record
  of the forge's would be a second record of the one episode jig's wait
  already is (jig's `waits.md`, 2, *One wait, one episode*).
- **A held answer** (`change/notices.md`, 1 and 2) is the change's wait
  from the step that holds it to the step that relays it or drops it,
  its asker ended. A blocker the record moves (a dependency landed while
  another is pending; room short once none is) is another wait, since
  its object and *since* move. A record an earlier build kept, with no
  blocker until the first step after the start writes one, reports
  none of its own till then. Its sender's notice and `change show` name
  the same blocker and *since*: all three read the one record. An
  answer held for message room waits on jig's message room, not on its
  forge, so no outage moves its bound. Held at the step figure, the
  change keeps the answer on its record; its release sets the stall's
  origin, so the figure counts afresh from it while the record's
  *since* stays as its sender was told.
- **A landed change** waiting on its verification reports that wait with
  the bound its design gives it (`../after-landing.md`, 6): its
  verification bound, *give up*, while no verdict has come; once red,
  the step figure from the step that turned it red, *hold* (row above):
  only a repair's verdict clears it, and a red change no repair has
  cleared within the figure is a stopped wait its holder hears of.
- **A quiet wait is still reported** (2026-11-24): where the change's
  policy waits with no instant of its own, its record says what it waits
  behind or that nothing bounds it, so its age shows; it invents no hold
  but the step figure's on the rows that name it. A read the step makes
  still counts its reads' own bound first (last row).

## 5. A landing's waits

From its step's wait (`../landing-waits.md`, 2), the top's own `read`
and room among them:

| Its wait | Kind | Object | Since | Bound |
|---|---|---|---|---|
| `release`, held | none | | | |
| `prepare` | none: its prepare is a live delegate | | | |
| a row below whose bound is a clock or a figure, its forge in an outage | `step` (2, *Behind an outage*) | the wait; the forge | the later of the outage's start and its last advance | none: behind an outage |
| a step waiting on its members' repositories' fresh reads after a start (`landing::judge`, a merge deferred: `catching-up.md`, 4) | `step` (2, *Waiting on the fresh reads*) | the wait; the forge's fresh reads | the start | the step figure, moved by its forge's outages; *hold* `read` |
| `ready`, `judgement` | `step` | the wait; the member's change, a task | its last advance | none: behind that change |
| `turn` | `turn` | the landing holding the turn | its last advance | none: behind that landing |
| `receipt` for a run of another landing | `step` | receipt; that landing, a task | its last advance | none: behind that landing |
| `run`, its own gate's run while that gate's clock counts it | `step` | run; the gate, the run | its last advance | the gate's clock: its timeout or its runner wait as the clock stands (`../landing-proof.md`, 2.1); *hold* |
| any other wait on the forge (`../landing-waits.md`, 3) | `step` | the wait; the member's change, or the round's pull request | its last advance | the stall from its last advance; *hold* |
| room | `room` (7) | | | |

The last advance and the bound on a wait on the forge, with its hold's
words, are `../landing-waits.md`, 3's. Its gate's clock is the
execution clock, which counts no outage (`change/stalls.md`, 2.2). At
the fresh reads' bound the landing holds `read`, WHAT 9's and WHY `not
there yet`.

## 6. A closer's waits

- **Since** its last step that advanced: a step that kept anything new on
  its row, a release, or the engine's start. The top keeps it unstored.
- **Its waits:**
  - holding an answer for its open step's change, for message room
    (`change/notices.md`, 2): `step`, its step; the held answer, then its
    message room; since the record's *since*; the step figure from the
    later of that *since* and its last step that advanced, a release and
    the engine's start among them, *hold*: its next step, due at once, is
    a wake, not a bound. A record each held answer, oldest first, at
    most four, first of its waits, beside its live change. It waits on
    jig's message room, not on its forge, so no outage moves its bound,
    as a change's held answer's (4);
  - delegating its change, at its close or land step, and waiting for
    that change: none (a live delegate);
  - at its land step, reading its goal's and its base's tips and whether
    the base holds the goal's tip (`branches-closer.md`, 1): `step`, landing,
    the step figure from its *since*, *hold*;
  - at its land step while the operator holds every landing: `step`,
    landing, none: an operator's hold;
  - at its report step, reading pull requests, checks and job logs: `step`,
    reporting, the step figure, *hold*;
  - waiting on its goal branch's making: `step`, its goal branch's making,
    the step figure, *hold*.
  - any of these with a figure but a held answer, while its forge is in
    an outage: behind it (2), its figure counted afterwards from its
    *since* with the outage's gap added.
- **At the bound** the closer is held as a closing step's hold is
  (`branches-closer.md`, 1), with 9's words: `no progress at landing for 30
  minutes: waiting for whether main at 89abcdef0123 holds the goal's tip
  0123456789ab; the last answer: not there yet`.

## 7. Room

A waiter in the outbox's line (`room.md`, 3), a change, a landing, a
release or a making:

- **Since** it joined the line. The top keeps it with the place, unstored:
  a place restored at a start joins at the start.
- **Object:** the waiter's step, and the entries holding the room, oldest
  first, at most four, each with its writer as owner.
- **Bound:** while an entry or a reservation holding the room is a live
  task's, the waiter is behind the oldest such task: that task's own
  waits bound it (the draft, 4.1). Once every holder's owner has ended,
  the waiter takes the room figure from the latest of those ends, or from
  its *since* where that is later, and holds at it. While its forge is in
  an outage that figure's wait is behind it (2), and the outage's gap
  after the figure's start moves its bound.
- **An owner's end** is when the forge learns that the entry's writer
  closes or ends (its settling, its ending), kept with the entry,
  unstored; an entry restored whose writer is no live task has its end at
  the start.
- **At the bound:** a change is held as its stall holds it, a landing
  holds `read` (`../landing-waits.md`, 3), a release fails and a making
  gives up (8), each with 9's words, WHAT `room in the forge's outbox,
  held by entry E of ended task T`, E the oldest holder. A held change or
  landing keeps its place (`room.md`, 3).

## 8. A making and a release

A goal branch's making runs for its goal's task, and a release's cleanup
for its closing task. Neither task's waits are the forge's to report: a
goal is an agent's task, and a closing task waits on its own ending,
which no wait of the record names (jig's `waits.md`, 3). So each keeps
its bound in the top alone, from its last step that advanced, unstored:

- **A making** (`branches.md`, 1), whose reads (its branch, its landing
  tip) have been retried past the step figure with no write in flight,
  gives up: it fails as a refused making does, its goal's effect failing
  with 9's words, and the goal's run decides what follows. A making past
  its room's bound (7) gives up the same way. Its branch's creation, once
  in flight, is never given up.
- **A release's cleanup** (`effects.md`, 1), waiting past the step figure
  on its reads (fresh observations, a writer's reread, a goal branch's
  making) with no write in flight, fails as a failed reread fails it, with
  9's words. Past its room's bound (7) it fails the same way. Its
  comment, close or branch deletion, once in flight, is never given up.
- **Through an outage** of its forge, a making's and a release's bounds
  stand still: neither gives up nor fails while it lasts, and each bound
  moves later by the outage's gap after its last advance (2).

## 9. At the bound

- **Its words** are a change's stall's shape (`change/stalls.md`, 3):
  `no progress at STEP for N minutes: waiting for WHAT`, N the bound's
  figure in whole minutes, followed, where the wait was on a read the
  forge answered or refused, by `; the last answer: WHY`, WHY in
  `../landing-waits.md`, 3's terms. STEP is the procedure's step as 3
  names it, `making` for a making and `release` for a release's cleanup.
  A change keeps its stall's words as they are; a landing's are its own
  (`../landing-waits.md`, 3). For the fresh reads (2), WHAT is `forge
  N's fresh reads since the start`, with no last answer: `no progress at
  checking for 30 minutes: waiting for forge 1's fresh reads since the
  start`.
- **At the step figure** (4 and 6), WHAT is, for an answer held for
  message room, `message room to relay the answer to question Q`, Q the
  oldest held answer's question as its sender's notice names it
  (`change/notices.md`, 1); for a
  train jig refused, `landing L's make, refused by jig`, L the refused
  make, with `; the last answer: WHY`, WHY jig's reason as the refusal
  stores it (`../landing-forming.md`, 3); for a red change, `a run that
  passes the failures blamed on its merge M`, M the merge commit's
  first 12 hex digits:

  ```
  no progress at producing for 30 minutes: waiting for message room to relay the answer to question 30
  no progress at ready for 30 minutes: waiting for landing 40's make, refused by jig; the last answer: Live
  no progress at red for 30 minutes: waiting for a run that passes the failures blamed on its merge 89abcdef0123
  ```

  A closer's STEP is its step's, as 3 names it.
- **What a hold keeps** is what any hold keeps today: the task's place in
  the outbox's line, passed over while it is held, and an ask's
  reservation given back (`room.md`, 3); its entries in flight, each with
  its read-back as its wake. A write in flight is never given up: its
  outcome is recorded on the held row whenever it comes. A held change
  gives up the landing turn as it does today (`change/stalls.md`, 5); the
  turn is the landing train's (the draft, 11).
- **Its hold escalates** as every hold does (`change/stalls.md`, 5), and
  a release starts a fresh wait, its next step an advance.

## 10. Across a restart

- **Stored:** a change's stall's origin, `Change.since`, and its
  readiness, each a sign-off's *since* (4); whether a change settles in a cohort
  (`../landing-turn.md`, 2); a train's refusal with its *since* and its
  retry (`../landing-forming.md`, 3); a held answer's blocker and its
  *since*, a change's and a closer's (`change/notices.md`, 2); a chat's
  wait for its offer's end, its *since* its copy's change's `wake`
  (`../copies/wake.md`, 3 and 5), reported again for each such chat as
  the forge's catching up begins: a start finds the same episode.
- **Started again at the start:** a change's reads' count, a landing's
  last advance, a closer's, a tier's run's, a follow's, a making's and a release's, and a waiter's
  join and its holders' owners' ends, each of which lives in memory: it
  is counted again from the start, as the draft allows for a wait whose
  place lives in memory (the draft, 3.4). So are a forge's outages
  (`keeping-up.md`, 5), recorded again as the start's own calls find
  them, and the wait on the fresh reads, whose *since* is that start.
- **Counted again from the start, its *since* stored** (2026-11-30): the
  step figure of an answer held for message room, a train jig refused
  and a red change (4 and 6) counts from the later of the wait's stored
  *since* and the engine's start, so no such wait passes its bound at a
  start, nor at the upgrade that first bounds it (the draft, 3.4); the
  record keeps its *since*, so its age shows as stored.
- The core floors each *since* by its kind's floor (jig's `waits.md`, 7).

## 11. A tier's run's waits

An after-landing tier's run task (`../after-landing-runs.md`, 2) waits on
its forge alone: it has no delegate, so every wait it is in is the
forge's to report (2), and none is jig's `news` (2026-11-30, the draft,
3.2).

- **Since** its last step that advanced: a step that kept anything new
  on the tier's record or its run's flight (a write's outcome, a reading
  that moved its run's state, a read report), a release, or the engine's
  start. The top keeps it unstored (10).
- **Its baseline,** read before its run's task is made, the tested
  commit being one of the task's words and parameters
  (`../after-landing-storage.md`, 1), is no task's wait: no task idles
  on it, so nothing reports it and no figure holds it (2026-11-30, the
  change's question).
- **Its waits,** the first row that holds, in this order:

| While its run | Kind | Object: step and things | Since | Bound |
|---|---|---|---|---|
| is held: on its faults, its wait for a runner, or this section's step figure | none | | | |
| has its forge in an outage, at a row below whose bound is a clock or the step figure | `step` (2, *Behind an outage*) | its step; the forge | the later of the outage's start and the row's *since* | none: behind an outage |
| waits on its repository's fresh reads after a start, or on its restored entries' first look (`catching-up.md`, 4) | `step` (2, *Waiting on the fresh reads*) | its step; the forge's fresh reads | the start | the step figure, moved by its forge's outages; *hold* |
| holds a place in the outbox's line | `room` (7) | | | |
| would dispatch while another flight dispatches its workflow at its commit with its inputs | `step` | dispatching; that flight's task | its *since* | none: behind that task |
| is dispatched, its execution clock counting it waiting or blocked for a runner (`../after-landing-runs.md`, 2, *A wait for a runner*) | `step` | waiting for a runner; its run | its *since* | the instant the clock reaches `forge.change_policy.runner_wait_ms`, as the clock stands; *hold* |
| is dispatched, its clock not counting: running, or not yet read | `step` | running; its run, where it knows one | its *since* | none: no deadline (`../after-landing-runs.md`, 4, *A tier's running*) |
| any other step: a read (its run's report, its jobs' state) or a write in flight (its branch made or deleted, a dispatch or a rerun, a probe's branch, its verdict's statuses and comments) | `step` | its step; its pending write's entry, or its run where the read is of it | its *since* | the step figure; *hold* |

- **At the runner wait** the run is held as the tier's design holds it,
  `held after M minutes waiting for a runner`
  (`../after-landing-runs.md`, 2): the record's bound is that hold's
  instant, and the clock, kept on the run's flight, carries it across a
  restart. Its execution clock counts no outage, so behind one the wait
  has no bound (2).
- **At the step figure** the run is held with 9's words, STEP its step as
  3 names it and WHAT what it waited on: `entry E of task T` for a write, `run N's report` or `run
  N's jobs` for a read, each read followed by its last answer where the
  forge gave one; its task's words name the tier and the run as its other
  holds' do (`Tier NAME run N`). Held so, it posts no status; its
  release takes the step it was at again, a read asked afresh and a write
  in flight kept, its faults as they were.
- **Running has no bound:** a bound on a run that runs would be a new
  figure, the user's (`../after-landing-runs.md`, 4); the record shows
  the run's age.

## 12. A follow's waits

A follow's task (`follows.md`, 4) waits on its source, on its owner, or
on its delegates, its follow changes and its person tasks, whose waits
jig computes (2, 2026-11-30, the draft, 3.2).

- **Since** its last step that advanced: a step that kept anything new
  on the follow's record (an entry queued, an act applied, a change
  made, a delegate's end), a read's answer that moved its cursor, a
  release, or the engine's start. The top keeps it unstored (10).
- **Its waits,** the first row that holds, in this order:

| While the follow's task | Kind | Object: step and things | Since | Bound |
|---|---|---|---|---|
| is held | none | | | |
| has an entry ended without landing (`follows.md`, 4, *An end without landing*), the oldest, waiting for its owner to start or skip it (`follows.md`, 5) | `step` | waiting for its owner; the owner, a task for a standing role, a person (17) for a person | the step that marked the entry ended | the sign-off figure from that *since*, *overdue* |
| has a live delegate, or a question it relays open | none | | | |
| has its forge in an outage, at a row below whose bound is the step figure | `step` (2, *Behind an outage*) | its step; the forge | the later of the outage's start and the row's *since* | none: behind an outage |
| waits on its source's fresh reads after a start (`catching-up.md`, 4: `follows::resume`, `follows::next`, `follows::finish_range`) | `step` (2, *Waiting on the fresh reads*) | reading its source; the forge's fresh reads | the start | the step figure, moved by its forge's outages; *hold* |
| has a read of its source in flight, the branch's tip or a range from its cursor (`follows.md`, 3) | `step` | reading its source | its *since* | the step figure; *hold* |
| any other wait: its source's next landing | `step` | watching its source | its *since* | none: *standing* |

- **Its owner's wait** is reported beside its live delegates and listed
  before them, as a held answer is (2), so the task's line names it;
  past its bound the record is the overdue entry the views show (the
  draft, 9), and nothing holds the follow, so the owner's own start or
  skip is taken at its next step. A person owner sees it under Needs
  you, a row of the forge's `approvals` document carrying the record's
  *since* and bound (`follows.md`, 4, *Its owner is asked*;
  `../../client/forge/records.md`, 12). Its *since* is kept in the top,
  unstored: a restart starts it again (10). The user's answer,
  2026-11-30: a restart or a skip is a person's decision.
- **Watching its source has no bound:** waiting for the source's next
  landing is the follow's work, as a standing role's `news` is (jig's
  `waits.md`, 5, *standing*), so the record shows its age and nothing
  holds it. The user's answer, 2026-11-30.
- **At the step figure** the follow's task is held with 9's words, STEP
  `reading its source` and WHAT `the moves of SOURCE BRANCH from
  COMMIT12`, SOURCE as `OWNER/NAME` and COMMIT12 its cursor's first 12
  hex digits, followed by the read's last answer where the forge gave
  one: `no progress at reading its source for 30 minutes: waiting for
  the moves of acme/vsr main from 0123456789ab; the last answer: not
  there yet`. Held so, it takes no step: an owner's act is kept on its
  record as any is (`follows.md`, 5) and applied by its step after the
  release, which asks its read afresh.

## 13. Open questions
- **A rate refusal is no outage** (`keeping-up.md`, 5): a wait whose
  reads the forge's reset holds still counts toward its bound, so a reset
  later than the step figure holds it. Default: so; the reset is a known
  instant the forge's words name.
- **A live gate's task or prepare:** jig shows the delegate, not the
  stall that bounds it. Default: so, jig's rule (jig's `waits.md`, 4).
- **Unstored clocks:** a restart starts a landing's, a closer's, a
  release's and a room wait's clock again, and the count toward the
  step figure of a held answer, a refused train and a red change (10).
  Default: so; a stored one would let a bound outlive restarts, at the
  price of a stored field each.
