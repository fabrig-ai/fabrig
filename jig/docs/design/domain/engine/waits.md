# A task's waits

Provisional, 2026-11-30. What a task waits for, as records: each wait's
kind, what it waits for, since when, until when and what happens then,
who hears, and why a question it waits on is deferred; how the core
computes them, how a connector's procedure reports its own, and how they
read across a restart and an upgrade. Written from
`temper/docs/design/draft/bounded-waits.md`, 3, 4.1, 5.2 and 9, and its
deferrals from `temper/docs/design/draft/deferred-questions.md`, 8.
What happens when a bound comes is the tasks' design for jig's kinds,
and the application's for a procedure's (the draft, 4.2): this document
gives every wait its bound and names what happens at it.

## 1. In one page

- **A wait is a record** (2): the task it waits at, its kind, its object
  by number, its *since*, its bound with what happens at it or the reason
  it has none, who hears, and, on a wait for a question, its holder's
  deferral of it.
- **The kinds are one closed set** (3): jig's eight, which the core
  computes, and a procedure's four, which its connector reports.
- **Computed, never stored** (4): the core computes a task's waits as it
  makes a line or a document, from the facts it keeps, in one order. A
  line carries the first and the nearest bound; a document those two and
  every one of its own, and, apart, its askers' waits for the questions
  it holds.
- **Every wait has a bound or a reason** (5): its own clock where it has
  one, else its kind's figure from the `waits` table of the core's
  limits, else one of five reasons for none.
- **A procedure reports its own** (6): its connector tells the core what
  its task waits on, in the same record, and the core lists it as its own;
  so may a connector for an agent task holding one of its topics.
- **Old work starts its clock at the upgrade** (7): each kind's floor,
  kept once, is the earliest *since* a wait of that kind reads.

## 2. The record

| Member | What it is |
|---|---|
| task | the task the wait is at; on a line that names a wait in its subtree (4), that task |
| kind | one of section 3's |
| object | what it waits for, by number, in its kind's form (3) |
| since | when this wait began (3), never when its task began, and never before its kind's floor (7) |
| bound | the instant it ends if nothing moves it first, with what happens then: *hold*, *pass up*, *overdue* or *give up* (the draft, 4.2); or none, with its reason (5) |
| hears | the task's escalation holder, as an escalation of the task would name it now (`../people/README.md`, 4): a task, a person or a project's role; none where nothing would hold it |
| deferral | on a wait for a question, its `question` wait or its `party` wait, the deferral its current holding keeps (`../tasks/deferrals.md`, 2 and 3): its `until` (the answer to question Q, task T's end, or an instant), its reason, and its *since*, the act's instant; none where that holding keeps none, as a party's, which defers nothing, and none on every other wait |

- **One wait, one episode:** a wait's identity is its task, kind, object
  and *since*. A wait whose object or *since* moves is another wait, and
  a step that changes nothing it waits on keeps the wait it was in.
- **A deferral is no part of the episode**
  (`temper/docs/design/draft/deferred-questions.md`, 8): a holder deferring
  the question, deferring it again, or its deferral being met or ending
  dead changes the member alone. The wait keeps its identity, its
  *since* and its bound, which no deferral moves
  (`../tasks/deferrals.md`, 6). It is computed from the holding as the
  rest of the record is, so nothing is kept for it; a holding the
  previous build kept reads as none (`../tasks/deferrals.md`, 7). Met,
  it stays until a fence takes its entry (`../tasks/deferrals.md`, 5),
  as the holding keeps it.
- **Whose vocabulary:** the record is the core's, beside the documents
  that carry it (`vocabulary.md`). It names the owners' values: the
  tasks' holders and resources, the people's entry kinds, the next run's
  wait as the task's document gives it, a deferral's `until` as the
  `defer` form names it (`../tasks/deferrals.md`, 3). Its deferral is
  the holding's projected for those who wait: its attempt, its
  condition's identity and its met entry stay the holder's. An
  application's connector names it for its procedures (6), and the
  client contract carries it as it is
  (`../../client/domain/contract/documents.md`, 1).

## 3. The kinds

A closed set, so that every view, test and tool reads the same names.

| Kind | Object | Since |
|---|---|---|
| `party` | an entry waiting at a holder, a task, a person or a role: a question, a proposal, an escalation or a person task, by the people's entry kind and its number | its arrival at that holder: the question's asking, the proposal's or the escalation's own *since*, the person task's wait (`../people/README.md`, 7) |
| `question` | the task's own open question to the task that requested it, by number, and that task, its answerer | its asking |
| `dependency` | the pending task | its addition, or the task's making for a dependency it was made with |
| `resource` | the resource, by its name, and the task holding it where one does | its queue join, or the fresh join a return to the queue makes (`../tasks/holds.md`, 2) |
| `account` | the next run's wait for an account, a source or a credential, as the task's document names it (`../accounts-uses.md`, 1.3), with its reset where one is known | its entry into its phase |
| `host` | the next run's wait for a host, a worker or a slot, as the document names it | its entry into its phase |
| `delegate` | the live delegate | its making |
| `news` | the task's subscriptions by number and its armed timer: what can wake it | its park: its run parked, or its live run waiting as the fleet last observed it; a run that parks after a quiet wake keeps the *since* of the park before (below) |
| `step` | a procedure's step, and what it waits on: an effect, a job, a read or a write | reported (6) |
| `room` | a table's room, and the entries holding it, with their owners | reported |
| `turn` | the task holding the turn, or the queue's head | reported |
| `sign-off` | the rule, and the roles that can still sign | reported |

- **A quiet wake keeps `news` running** (the draft, 4.1 and 5.2). A
  run, everything from the wake that ends a task's park to the run's
  next park, its retries and continuations included, is **quiet** when:
  - its task was woken from that park by its own timer alone: every
    message its attempts' starts carried is a `timer` word of the
    task's own (`../tasks/messages.md`, 4), and no other message or
    entry was relayed to them. The `question` and `words` reasons, which
    stand while a question asked of the task is open or its words are
    unrecorded (`../tasks/messages.md`, 6), bring nothing new;
  - and it took no step: no call of its that the core admitted changed
    anything. Every call is a step but a read, its `wait`, and a
    subscription to a timer or the end of one; a refused call changes
    nothing.

  The park that ends a quiet run keeps the `news` wait's *since* from
  the park before it, and counts one more **quiet wake**. Every other
  park starts a fresh wait, its *since* the park and no quiet wakes:
  the first, one after a wake that brought news, and one after a step.
  A release starts a fresh wait too (the draft, 4.2). So a task that only
  wakes on its timer reaches its `news` bound, counted from the park
  before its first quiet wake, and is held there (5), its words counting
  its quiet wakes (`../tasks/lifecycle-holds.md`, 1); a park past that
  bound is held at the alarm that follows it, with no wake between. A
  standing task's or a conversation's `news` keeps its *since* the same
  way, and still has no bound (5). A live run that waits keeps its
  observation's *since* (9): what its run brought and did decides its
  park. *Why the run, not the wake:* a timer wake whose run reads,
  finds a change and acts on it is a task at work, and only its calls
  show it.
- **Where it is kept:** the task's record keeps its `news` wait's
  *since* and its quiet wakes, written at each park and cleared by a
  release (`../../protocol/store/records.md`, 1); a record without them
  reads as its park, as the build before read it. Whether a live run is
  quiet so far is kept in memory alone (7).
- **A procedure's things** (`step`, `room`, `sign-off`) are each a code
  of its connector's, a number and the task owning it where one does:
  the connector's codes are its own, as an application's parts' kinds
  are (`views.md`, 2), and its client names them. At most four, the
  oldest first.
- **A task backing off between tries** is in an `account` wait, whose
  reset is its retry; **one whose worker is suspended** is in a `host`
  wait, whose reset is the suspension's end.
- **A proposal waiting at a policy** (past its tree's root, or a
  settings proposal at the deployment's) is a `party` wait at the role
  that decides it, as the people's inbox shows it
  (`../people/README.md`, 4 and 5): a settings proposal at the
  deployment's `owner` role. One still pending when its policy names no
  role that may decide its kind (`../tasks/proposals.md`, *Where they
  wait*) waits at its project's `owner` role, the role that may change
  that policy and so the only one that can move it; no inbox gains an
  entry by it. Either is the project's last holder: *overdue* at its
  stall (5).
- **A task closing** (`../tasks/lifecycle-endings.md`) waits on its own
  ending's settlement, which its phase names: no wait of this record
  (section 9).

## 4. A task's waits

- **Which:** a live task has
  - each entry of its own waiting at a holder (`party`): its questions to
    a party, its proposals, its escalation while held, and, as a person
    task, itself;
  - each question of its own to its requester still unanswered;
  - while it is kept (`../tasks/lifecycle-endings.md`, 1), each pending
    dependency;
  - while it waits in a resource's queue, that resource;
  - while its next run waits, what it waits for (`account` or `host`);
  - while it is idle, the waits a connector has reported for it (6), a
    procedure's or an agent task's, with or without a live delegate;
  - while it isn't working, each live delegate;
  - while it is idle with no live delegate and no report, `news`.

  A procedure reports beside a live delegate only what it knows that
  delegate stands behind, an answer it holds for it among them
  (temper's `domain/forge/waits.md`, 4), so its report comes before the
  delegate's wait, and its line names it where no earlier group's wait
  comes first. An answer held behind a dependency the task is kept for
  comes after that `dependency` wait, which its line names first: the
  same task holds both, and the report stays among the task's own.

  A task is **working** while its run is live and not waiting: it has its
  `party` and `question` waits, and, kept, its `dependency` waits, since
  the keep refuses its effects that wait for dependencies while the run
  finishes its turn (`../tasks/lifecycle-endings.md`, 1); none other. Its
  line's first wait stays none and what it waits on stays *nothing*
  (`views.md`, 3); its nearest bound counts them. An ended task has none.
- **Passed up, still one wait:** a question passed up
  (`../tasks/messages.md`, 2) is one wait of its asker's, at its current
  holder, since its arrival there: a `question` wait while a task holds
  it, a `party` wait while a party does. A person task offered to its
  next holder (`../people/README.md`, 7) is one `party` wait, at that
  holder, since its offer there; its first addressee's inbox entry is no
  second wait.
- **Their order:** as listed, each group oldest first by *since*, then by
  number. `task show` lists them so.
- **A line's first wait** is the oldest entry waiting at a person or a
  role in the task's live subtree, itself included, as `views.md`, 3's
  first rule finds it; else none while the task is working; else the
  first of its own. Its **nearest bound** is the earliest bound among its
  first wait and its own waits, with that wait's kind and what happens at
  it. Both come from the walk the line's wait takes today, within tasks
  per tree.
- **A document's waits** are its line's first wait and nearest bound,
  the same two its line carries, then every wait of the task's own, in
  order, within the document's lines, and their count.
- **A holder's received questions**
  (`temper/docs/design/draft/deferred-questions.md`, 8): a task's
  document lists, apart from its own waits, each question whose current
  holding is the task's (`../tasks/deferrals.md`, 2), at its first
  holding or passed up to it, heard or not, as its asker's wait for it:
  the same `question` record its asker's document lists, its deferral
  among it. They are oldest first by *since*, then by number, within the
  document's lines, with their count. None of them is a wait of the
  holder's own: none is in its line, its nearest bound or what it waits
  on. A question asked of a task other than its asker's requester is no
  wait of its asker's (3), has no bound and can't be deferred
  (`../tasks/deferrals.md`, 3), so it is not among them; the holder's
  brief still shows it (`briefs.md`, 1.2). A question a party holds is
  in that party's inbox (`../people/README.md`, 4). A run's `read_task`
  of the task lists the same (`executors-tools.md`, 1).
- **What a task waits on** (`views.md`, 3) is a line's summary of these:
  its values are those that section gives, computed from the records,
  so the two never disagree.

## 5. Bounds

- **A wait with its own clock keeps it** (the draft, 4.1): an
  escalation's and a proposal's stall, a person task's stall and a
  resource queue's wait, each its limit counted from the wait's *since*
  as the record has it (7), so a wait begun before the upgrade counts from
  the upgrade. A procedure reports the instant of a clock of its own (6).
- **A wait with no clock** takes its kind's figure from the `waits` table
  of the core's limits, one name per kind: `waits.question_ms`,
  `waits.party_ms` (a question waiting at a person or a role),
  `waits.news_ms`, `waits.host_ms`, `waits.account_ms`, `waits.step_ms`,
  `waits.room_ms` and `waits.sign_off_ms`. Each is positive, taken at
  the next start, and overridden by a deployment's `limits` setting as
  the core's other limits are (`settings.md`). Its stock is the user's,
  in jig's standard profile (the draft's status, Open). Its bound is its
  *since* plus the figure, or the task's deadline where that comes first.
  An `account` or `host` wait with a known reset counts the figure from
  the reset instead, where that is later, and a `question` wait whose
  holding's escalation link cleared counts it from the clearing, its
  `recount` (`../tasks/deferrals.md`, 6.2), where that is later.
- **A `dependency` or `delegate` wait** is bound by the task's deadline.
  Every deadline a bound takes here is the one the task is held at, its
  deadline moved later by the time the task spent suspended
  (`../tasks/lifecycle-holds.md`, 1), so that a record's bound is the
  instant its outcome is taken.
- **No bound,** each for its reason, which the record names and the views
  show with the wait's age:
  - *no deadline:* a `dependency` or `delegate` wait in a task with none;
  - *standing:* the `news` of a standing task (`../tasks/standing.md`) or
    a conversation, with no deadline, whose work is to wait for its
    party's words;
  - *behind task N:* a wait behind another task, a turn or a room, which
    that task's own waits bound (the draft, 4.1), reported (6); and a
    `question` wait whose holding's escalation link stands
    (`../tasks/deferrals.md`, 6.2), behind the task whose own wait
    carries it up: the person task the link names, or the holder itself
    for its own question. Where its asker has a deadline, that is its
    bound instead, as the deadline caps every wait;
  - *an operator's hold:* reported (6);
  - *behind an outage:* a procedure's wait behind an outage its
    connector records of what the wait's object names (the draft, 4.1
    and 4.3), reported (6). Its *since* is the outage's start where the
    wait began before it, so the views show the outage's age; once the
    outage ends, the connector reports the wait's own bound again, moved
    later by the outage's gap. The core keeps no outage of its own, and
    a task's deadline stays as suspension alone moves it.
- **What happens at the bound,** by kind:

| At bound | Kinds |
|---|---|
| *hold* | `dependency`, `delegate`, `news`, `resource`, `account`, `host`, and a procedure's `step` and `room` unless it reports otherwise |
| *pass up* | `party` at a holder past which another holder covers the entry; `question` |
| *overdue* | `party` at the project's last holder, which no other covers; `sign-off` |
| *give up* | a read its caller may lose, reported |

- **Who covers what passes up:** an escalation, a proposal and a
  question pass to the next holder their route finds, a task or a party
  (`../tasks/proposals.md`, *Where they wait*); a person task passes only
  to a party, since a party answers it (`../people/README.md`, 7). A
  `question` wait whose route finds no holder past its current one is
  *overdue*.
- **Taking the outcome:** jig's kinds' outcomes are taken where their
  owners say: a hold, and a question's pass up, by the core's bound alarm
  (`../tasks/lifecycle-holds.md`, 1; `../tasks/messages.md`, 2); a
  resource's hold, an escalation's and a proposal's pass up, and a
  person task's offer, by their own clocks (`../tasks/holds.md`, 2;
  `../tasks/proposals.md`; `../people/README.md`, 7). An *overdue* wait
  is taken by no one: past its bound it is overdue, with no timer after
  (`../tasks/proposals.md`, *Overdue at the last holder*).

## 6. A procedure's waits

- **Its connector reports them** to the core, through the root, as it
  reports its parts' marks (`views.md`, 2): the task, and its waits, at
  most four, each a kind, an object, a *since*, and a bound: its own
  clock's instant with what happens then, its kind's figure with what
  happens then, or none with its reason. A report replaces the last one;
  an empty report leaves the task to its delegates' waits, or to `news`
  with none (4).
- **When:** whenever they change, after a step that changes them or a
  fact it reads that does (`../connectors-procedures.md`, 1.2), and once
  for each of its live procedure tasks after a start, as its catching up
  begins (`restart.md`). A read again that changes nothing reports
  nothing, so its wait keeps its *since*.
- **An agent task's too:** a connector reports, in the same record, for
  a live agent task that holds a subscription to one of its topics
  (`../tasks/messages.md`, 4), what it knows that task waits on: temper's
  forge reports so a chat's wait for its offer's landing (temper's
  `temper/docs/design/domain/copies/wake.md`, 5). It is listed while the
  task is idle, its run parked (4), in place of its `news`, and it is
  kept, replaced, dropped and reported again after a start as a
  procedure's is. *Why:* the connector knows what moves such a task next
  as it knows a procedure's, and one record keeps every view of what a
  task waits on agreeing.
- **The core keeps** each live task's last report, in memory
  alone, within its live tasks, and drops it when the task ends. A report
  naming a task that is neither a live procedure of that connector nor a
  live agent task holding one of its topics, or past its bounds, is
  refused whole, and the connector is told why.
- **It lists them as its own:** the core floors their *since* (7) and
  makes a figure's bound from it, as for jig's kinds.
- **One rule each, read by a world without a core:** what a report may
  hold, whatever its task (at most four waits, each kind with its
  object's form and at most four things, a figure only for a kind that
  has one), and how a reported wait becomes a record are each one pure
  function of the core's, which its admission and its listing call:
  `jig_domain_core::check_report(waits: &[Reported], figures: Figures)
  -> Result<(), ReportRefusal>`, and `jig_domain_core::reported_wait(task:
  u64, wait: &Reported, since: Wall, figures: Figures, deadline:
  Option<Wall>) -> Wait`, its *since* already floored. A world that keeps
  a connector's reports with no core calls the same two, its *since* as
  reported and no deadline (temper's `testing/engine-checks.md`, 3.2).

## 7. Across restarts and upgrades

- **A restart** finds the same waits: each is computed again from the
  stored facts section 3 names, with its *since* unchanged. A
  procedure's come back with its connector's report after the start
  (6), their *since* from its own stored facts; a live run's `news`
  starts again from its next observation, since its place lived only in
  memory. A `news` *since* kept across quiet wakes is the task record's
  (3), so a start finds it and its count unchanged; whether a live run
  was quiet lived only in memory, so a run live across a start ends in a
  fresh wait at its park.
- **Each kind's floor** is the wall time at which the deployment first
  kept a wait of that kind: for jig's kinds, the first start of a build
  that computes them, set by that start's restore; for a procedure's,
  the core's first report of it. The core keeps the floors in its
  deployment record, an optional member whose absence is no floors, and
  sets each once.
- **A wait's *since*** is the later of its fact and its kind's floor. So
  a store the previous build wrote opens with every wait's *since* at
  the first start, none past its bound, and its bound counting from
  then (the draft, 3.4).
- **A fact a later build adds** to a wait is an optional member; its
  owner reads its absence as the first start of the build that reads it.

## 8. Who reads them

- **A task's line and its document** (`views.md`, 3), and through them the
  client contract's (`../../client/domain/contract/documents.md`, 1),
  each wait with its deferral; a holder's document its received
  questions (4).
- **A run's `read_task`** of a task: its received questions, with their
  deferrals, apart from the credits of its own questions
  (`executors-tools.md`, 1), so a coordinator reading its own task sees
  what it deferred.
- **An application's views of a procedure** read its task's waits as
  every client does: temper's `change show` names the deferral of the
  question its change asked of its requester from the change task's own
  wait (temper's `domain/forge/waits.md`, 4).
- **A project's waits,** every live task's own, a page, nearest bound
  first, a report beside a live delegate before the delegate's waits it
  explains (`../../client/domain/contract/reads.md`, 1.2), and a need's
  bound on its inbox entry (`../../client/domain/contract/documents.md`,
  1, *an inbox*).
- **The worlds' record check** at each driver's quiet point, and its
  judgement that no record stands past its bound but an *overdue* one
  (`../testing-fakes.md`, 1.1 and 1.2).
- **A bound's outcome:** the tasks' own design for jig's kinds (5,
  *Taking the outcome*), the application's for a procedure's (the
  draft, 4.2).

## 9. Open questions

- A closing task's waits on its run, its effects and its releases: no
  kind of section 3 names them, and their bound is their phase's.
- Bounds learned from how long each kind of wait takes on a deployment,
  rather than fixed figures (the draft, 13).
- A live run that waits again after each wake of its own timer, and
  never parks: each of its waits is a fresh `news` wait from its
  observation (3), which the fleet keeps in memory alone. Keeping the
  *since* across its quiet waits as a park keeps it would need the
  core to follow the run's waits as it follows its parks.
