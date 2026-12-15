# A task's lifecycle: dependencies and endings

## 1. Kept by a dependency

A task its requester ends is not kept: it may start and run as ever,
and only its ending differs (9).

An active task with a pending dependency is kept: it stays active, with
its holds, its delegates and what its executor has done, and goes no
further until each is done. The tasks child keeps the promise, not the
executor: a charter or a procedure may also behave, but the refusals
hold if they don't. While kept, a task:

- **starts no run.** An agent task is never due. A run already live
  hears the amendment that kept it (`changes.md`), and may finish its turn.
  Its last pending dependency done or removed is a notice that wakes it
  (`messages.md`, 1), and its next run goes on from what the last one left, its brief
  saying what it waited for (../engine/briefs.md, section 1).
- **asks no effect that waits for dependencies.** Its connector says
  which kinds of effect do (../connectors-effects.md, 1.1). One asked while a
  dependency is pending is refused, naming it.
- **ends no way but failed or cancelled.** An agent's run that finishes
  done, with a result its contract takes, parks instead: its saved state
  is kept, no try is spent, and the task's activity names what it waits
  for (../engine/executors.md, 4). A procedure's step that ends it done is refused
  whole (../connectors-procedures.md, 1.2). A person's answer is refused, naming the
  dependencies (../people/README.md, section 7). A failure or a cancel ends it as
  ever.

What reaches it:

- **Messages wait in its inbox,** as for a waiting task, and wake it, as
  its policy says, once it is no longer kept. A live run hears what its
  policy lets through, as ever, and a procedure steps as ever (3).
- **Decisions wait above it.** A proposal or an escalation that would
  wait at a kept task waits at the nearest holder above it instead,
  since a kept task starts no run to decide it (`proposals.md`).
- **A cancel's grace** reaches a live run, as ever. A kept task with no
  live run, a kept person task, and one whose run parks during the grace
  cannot finish on their own, and are cancelled at once (`changes.md`).

What it keeps:

- **Its holds and pool slots.** Releasing them would run their
  connectors' release effects, and taking them again would mean queueing
  whole. So a kept task keeps them, and the waits they make for others
  are checked to close no circle (`holds.md`, 7).
- **One rule for going on.** Whether an active task may go on, and why
  not, is decided in one place of the tasks child, its reason typed: a
  pending dependency is one. A further reason to keep a live task from
  going on, its state and holds kept, is one more reason there, not
  another rule.

**Owing a question keeps it too.** A task its requester made owing it
a question (its spec's `asks`, set at creation and never amended, as
an application marks work to be agreed before it is done) owes one until
its first question-form message to its current requester is admitted.
Admission sets the durable `TaskRecord.asked_requester` latch, which is
never cleared: answering or retiring that question does not make the
obligation owed again. Before it has asked, its run that finishes done
parks with its saved state, consumes a run try, and hears a notice
naming what it owes that wakes it at once. Its next run goes on from
what the last one left with that notice to read. Exhausting its run
tries ends it failed, saying so (7); each run also spends within the task's budget.
Once it has asked, its own question keeps it, as below.

**Its own question keeps it too.** A task that asked its requester a
question, in the question form, still unanswered, is kept as by a
pending dependency, the reason naming the question: it ends no way but
failed or cancelled, and its run that finishes parks without spending a
try, whatever the form of its finish, `failure` among them, its activity
naming the question it waits for. A run that has asked has no reason to
finish until it is answered, so its finish is not taken: its result goes
with its attempt, and its next run hears the answer. This is a rule of
any task with its own question open, and of the run's own finish alone:
a run that fails without one (its tries, its budget or its account
spent), a cancel and a procedure's step that fails end it as ever. Only an
answer in that question's number releases this keep and wakes it (`messages.md`, 1),
letting its next run go on from what the last one left. An instruction
amendment, a note, or the person's answer to someone else is not that
answer. Its delegates, its holds and its other messages go on as for
any kept task. A question that ends unanswered lifts the keep: its asked
task ending with it open, or its cancel, wakes the asker with a notice
naming it. A move of the asker to a new requester (`changes.md`) carries its
open questions to that requester in the move's decision, each keeping
its number and activity line, as a successor's transfer does, so a goal
moved to its party asks that party directly and stays kept. A question
it asked through a person task, in words, is that task's, and detaches
as `changes.md` says; it keeps nothing.

**A credit names the question's parties and line.** Each open question
keeps a `QuestionCredit { number, answerer, asked, line }` in its asker's
record: `answerer` is the party allowed to use its reserved answer room,
`asked` the logical addressed party, each a `Party`; `line` is the
position of the question's activity line in the asker's record. Words
and time are read from that line, never copied into the credit; the
line does not name the addressed party.

**Question notices say which words they carry.** `QuestionEnded` carries
empty words, its kind naming the question's number. `QuestionAnswered`
names the asker in its word's `from` party and carries the person's
answer words within 256 bytes, including a
`[N bytes cut]` line when cut, with the prefix ending at a UTF-8 boundary.
Each received question reserves those 256 bytes beside its notice slot.
Stored notices with empty words still restore. `QuestionOwed` carries the
instruction: "You owe your requester a question: ask your plan with message, as a question, and wait."
Unanswered questions retired together produce one `QuestionEndedDue`
batch per asker; the core numbers each notice once.

## 2. Ended by its requester

A task is ended by its result, by its requester or by its closer (11),
or it stands, ended only by a cancel (`standing.md`, section 2):
its `ended_by`, fixed at its making. A result ends it by default. Its requester may end it
only if it is an agent's conversation with a person, its requester, or
a gathering a person requested (`gatherings.md`);
making it refuses any other shape, and a restart takes what was made
(../engine/restart.md). A gathering has no run, so what follows is an
agent's: its requester's `Conclude` is its word, and it ends done once
that is said and its delegates have ended (`gatherings.md`, section 3). It changes no right
to cancel. It travels with the task from the client's making, through
storage and preparation, to its run's charter (../hosts/charters.md, 4),
whatever the charter the task's agent shares with others.

A task its requester ends:

- **starts and resumes as ever.** Only a pending dependency keeps it
  from a run (8).
- **takes no run's finish.** A run that finishes, with any result,
  a failure among them, or with follow-ups, parks before its result is
  judged. The result and its follow-ups are discarded, and no try is
  spent. What the run spent, saved and committed stays, with its turns,
  its read fences, its delegates and its history. The discard writes no
  line of its own: it is the run's ordinary turn end, and the committed
  reply is the history's line. The fences of saved work, of charge and
  of messages are checked first, as for any finish.
- **ends as its requester says,** or by cancel. While it closes, a
  cancel keeps its partial result. A narrowing run goes Due, as ever,
  and a held task stays held.

The kept rule of 8 holds both facts, the dependency and this one,
apart: a task that is held from active keeps its requester's ending,
and one that is held from closing does not. A failure that is not a
finish, the run's own, keeps its retry policy whoever ends the task.
`End::Exceeded` is such a failure, not a finish: it holds at once by
6, retaining the requester ending through the hold.

## 3. Ended by its closer

A closer ends a task when nothing is left for its agent to judge: jig
decides when, by 2's rule, and the application's procedure decides
what, so that a model wakes for judgement alone and code does what is
mechanical once the task's work is done (temper's `domain/forge/branches-closer.md`,
1, a goal's landing).

- **Named at its making:** `ended_by` `Closer { connector, code }`, a
  procedure executor (3), given by its batch entry or its template
  (`../../protocol/configuration-templates.md`, 2), and fixed: no amendment changes
  it. Only an agent task that is no conversation takes one, and a
  gathering, whose closer is made once it is concluded and nothing of
  it lives, with no run (`gatherings.md`, section 3); any other
  shape is refused as `ended_by` is (`README.md`, section 4). What
  follows of runs and finishes is an agent's. Its making is refused,
  beyond authority, where the task's own delegation does not name the
  procedure (../authority.md, section 3), as a delegate's would be.
- **A finish parks it.** Its run is offered `finish`, as a run of a
  task its result ends is (`../hosts/charters.md`, 4), and a run that
  answers finished, done or failed, with follow-ups or none, is judged
  as any finish: the fences of saved work, of charge and of messages
  first, then its result against the task's contract
  (`lifecycle.md`, 7), a result the contract refuses failing the
  attempt as ever. A result the contract takes is committed as parked,
  as a park by `wait` is: its turns first, then its saved state, no try
  spent but where the task owes its requester a question (1); its ask
  to cancel its delegates honoured, as any finish's is, so that what it
  leaves live is still awaited; its follow-ups discarded, since they
  are made only as a result commits; and its result kept, its parked
  result (below), in place of any kept before. The rule of 2 then finds what
  it finds after any park: nothing left to await makes its closer, at
  once or when the last awaited thing ends (below), and a closer
  already live goes on. A narrowing run's finish is not taken, as ever,
  and a failure that is not a finish keeps its retry policy. So no run
  ends the task past its closer: the closer's success, its failures
  past the task's run tries, a run's own failures past its tries, or a
  cancel do.
- **Its parked result is its closer's to report.** The agent task's
  part keeps it (`record.md`, 2), `AgentPart.parked_result: Option<TaskResult>`, none until
  a run's finish is parked, while the task lives and through restart
  (`../../protocol/store/records.md`, 1); jig reads no word of it. The
  closer's procedure reads it from its task's record when it reports,
  so that what the run said reaches the closer's result, and so its
  requester (temper's `domain/forge/branches-closer.md`, 1, *The report*).
- **Why a finish parks, not a run offered none.** A run offered no
  `finish` would need a mode of smith's beside `Finite` and `Open`, a
  change to the worker's wire bridged both ways, and would lose what
  the run would have said, where a model's slip calls `finish` all the
  same. A finish parked is the rule 2 already holds for a task no
  result ends, judged first and its result kept, so the closer starts
  as it does after a `wait` and reports what the run wrote.
- **Made where the notice would be.** When the nothing-left-to-await
  rule (2) finds the task due again, and no closer of it is live, the
  tasks child asks the core to make its closer instead: one procedure
  task, the task's own delegate, made by the task as one batch with no
  run: its executor the named procedure, its words the fixed `Close
  your requester: nothing more will come.`, no parameters or inputs,
  its contract the task's own, its authority the task's own whole, one
  level shallower in delegation, and its budget `AsAllowed` within the
  task's (../authority-budgets.md, section 1). The task keeps the closer's number
  while it lives, stays idle, numbers no notice and spends no run try.
  A refused making (a budget or a limit reached) holds the task, its
  words naming the closer's refusal (6).
- **A connector's holding does not hold it off.** For its closer, rule
  2 counts every other awaited thing but no connector's holding the
  task holds, heard or not: the holding ends with the task, its owner
  told `ended` (`holdings.md`, 2), so an application may keep a holding
  at a task its closer ends until that end (temper's
  `domain/finding-holdings.md`, 5, a routed goal's end). Its
  reminders still wake the task as any entry does. The notice of a task
  its result ends still waits for its holdings (`lifecycle.md`, 2).
- **Nor does a watch of its own end.** A task subscription of the task's
  own whose target is the task itself and that hears no hold, such as
  the watch a deferral until the task's own end installs
  (`deferrals.md`, 3), is not awaited for its closer: nothing but the
  task's end, which its closer brings, can meet it. It stays installed
  while the closer runs, so a holding deferred so stays deferred, owes
  no reminder, and ends with the task, its owner told `ended` once
  (`holdings.md`, 2); its six hours still end it dead if the task
  outlives them (`deferrals.md`, 4).
- **Nor does what a deferral installs.** A watch or a timer that is a
  deferral's condition (`deferrals.md`, 3), its subscription named by a
  deferral of a holding the task holds that is not yet met, is not
  awaited for its closer, whatever it waits for: an instant, another
  task's end or its own. What the deferral defers is awaited as itself,
  as rule 2 counts it: a question the task holds, open, passed up to it
  or deferred, and a proposal or an escalation waiting for it, still
  hold the closer off; a connector's holding does not (above), nor does
  a kept message, which only its reminder comes before (`lifecycle.md`,
  2). *Why:* a deferral is a choice of when to be reminded, not work
  left to do; counted, a timer held a goal's closer off while the
  finding it deferred waited for that goal's landing, each waiting for
  the other. Its holding's own rule decides instead.
- **Its condition stays installed.** Making the closer removes no
  deferral and no subscription: each keeps its ordinary end rules
  (`deferrals.md`, 4) while the closer runs. Met, by its timer firing or
  its watched task ending, it makes the task due with its entry, as a
  holding's reminder does (above), and the closer goes on; dead, or
  past its six hours, its holding is owed again, a connector's due its
  reminder at once; otherwise it ends with the holding it defers or
  with the task, its owner told `ended` once (`holdings.md`, 2), its
  watch or timer removed with the task's subscriptions.
- **Still counted elsewhere.** A watch of any other task, a hold watch
  of itself and a timer that no unmet deferral names, one a run's
  `subscribe` made under an earlier build, still hold the closer off. The notice of a task its
  result ends counts every watch and timer as before, a deferral's
  among them (`lifecycle.md`, 2), and so does the stuck walk
  (`stuck.md`, 2), which a closer's making doesn't read.
- **Judged again at restart.** A restore asks again, of each idle task
  its closer ends that has no closer, whether its closer is due, by the
  rule its park used (2, or a gathering's, `gatherings.md`, section 3),
  and makes it where it is, as that park would have, with no run
  between and no try spent. So a task parked while a build counted more
  as awaited closes once a build that counts less restarts, without
  waiting for a wake.
- **Also when its last awaited thing ends while it is idle.** A
  delegate's end, an answer or a watch's end that leaves an idle task
  nothing to await, by the same conditions, makes its closer too, with
  no run between: a last result under `last_or_failure` (`messages.md`, 3) does not
  wake it, where a failure still does, and the result stays in its
  inbox, offered to its next run if one comes. A forced result, its
  delegate marked `wake`, a person task or a raised result
  (`lifecycle.md`, 7), is no such result: it wakes the task, and no
  closer is made until a fence takes it (`messages.md`, 3). So a goal's
  last change whose result raises lines is read by a run before its
  goal's closer lands the goal.
- **Its funds follow its task's runs, while its task funds it.** The
  closer is made funded by its task (above), and while its funder is
  its task, the closer's budget grows by
  what its task has left whenever the task is idle or waiting and the
  closer is not closing: after a delegate the task funds ends, after a
  run of the task answers, and after an amendment of the task. A run of
  the task, as it is claimed, takes back what the closer holds
  unreserved, the closer's budget becoming what it and its ended
  delegates spent and what it holds reserved, so that the task's
  judgement is never starved by its closer. Each of those growths makes
  the closer due (`Changed`, as a procedure's changed inputs do) where
  it is idle, whether it gave anything or not, so that a step the
  closer could not fund while a run held its funds is decided again
  once that run has answered (temper's `domain/forge/branches-closer.md`, 1).
- **Funded elsewhere, it keeps its own.** A widening of the closer by
  any giver but its task, a person's raise of its budget or an
  ancestor's, funds it anew from that giver (`../authority-budgets.md`, 1):
  its task is given back what the closer had left and keeps what it
  spent, and the task's reservation no longer holds the closer. From
  that commit its funds follow none of its task's runs: a run of the
  task is claimed against the task's own numbers, taking nothing back
  from the closer, and what the task has left no longer grows it. So no
  step takes from one funder what another reserved, and the closer's
  funds and its task's are each conserved where they are. The wakes
  stay: a run's answer, a funded delegate's end and an amendment of the
  task still make the idle closer due, since the task's park changes
  what its procedure reads. A widening by its task, a run's, funds it
  from its task again, and its funds follow its task's runs once more.
  The rule reads the closer's funder alone, so a closer stored funded
  elsewhere before it, and its task, restart and go on as they are,
  with nothing in either record changed. *Why:* refusing the raise
  would drop an amendment authority allows any task, and funding it
  through the task would make its giver fund the whole task.
- **A balance that can't be read holds the run.** A run of the task is
  claimed against the task's numbers less what its closer holds
  unreserved, while its task funds it. Where that can't be had, the
  closer showing more unreserved than its task reserves, a state no
  step makes, the run is never claimed: the root's preparation holds
  the task for its budget (`Budget`, `lifecycle-holds.md`, 1), as for a
  run its budget can't fund, and a claim that reaches the tasks child
  all the same is refused `Funding` before anything is written, so that
  neither the task's numbers, its closer's nor any ledger changes and
  nothing stops. Its release prepares it again.
- **Its success ends the task:** the closer ending done, its result is
  the task's: checked against the task's contract as a run's finish is
  (7), and the task closes with it (1), no run claiming it. A
  result the contract refuses holds the task, `Contract`, its words
  naming the closer. Its requester hears the task's result, never the
  closer's.
- **Its failure is the task's to judge.** A closer held, by a failure
  past its tries or a hold of its own (6), escalates to the task as
  any delegate does (`proposals.md`), and the escalations of the closer's
  own delegates pass the closer, a procedure, to the task. A closer
  that ends failed or cancelled is a delegate's result, which wakes the
  task by its policy; one that ends failed spends a run try, as a park
  with nothing to await does, so that a closer failing every time
  ends the task failed, saying so (7). The task's next park with nothing to await
  makes a closer again.
- **New work keeps it waiting.** A delegate the task makes while its
  closer lives (by a run, an accepted proposal or a batch) becomes a
  dependency of the closer in the same commit, added by jig as an
  amendment adds one (`changes.md`), so the closer is kept (8) until
  that work has ended: it steps, and cannot end done, nor so end the
  task, before the work. Its procedure reads the work as any kept
  procedure reads its dependencies, and decides what its own steps need
  again. A batch that would make a circle of waits through the closer is
  refused as any is.
- **Closed with the task:** a task that closes otherwise (a cancel, a
  failure past its tries) closes its closer as any delegate (1). Restart takes the closer as any task, and the task's record its
  number.
- **Its identity is retained.** A generated closer is marked as a closer
  when it is made. That fact stays on its task and ended summary even if
  the parent clears its live link or creates a replacement. A parent's
  ordinary-delegate tally counts live and non-cancelled ended delegates,
  omitting closers. Its live ones are *waiting* where nothing runs for
  them, the first of: held; waiting on a party, an entry in its live
  subtree (`../engine/views.md`, 3, *a party*); kept by its own question
  to its requester; kept by its dependencies (1) with no live delegate;
  not yet started. Every other live one is *running*: at work, or with
  work under it, whatever it waits on itself, so a procedure waiting on
  its delegate, or kept but stepping with a live delegate, runs. The
  rule reads the waits the line's walk computes (`../engine/views.md`,
  3), within the same tasks per tree. The existing all-delegate counts and dependency rules
  are unchanged. The client can read both the marker and the ordinary
  tally on task lines. A retained parent link can establish the fact for
  an older live closer; where older storage kept no evidence, it does
  not supply the fact. No title, recipe, or executor proves a closer.
