# A run's preparation

How the engine takes a task that comes due to its run's assignment, through
its own ports alone (`temper/docs/design/draft/jig-domain-api.md`, 4.4, 6.6
and 10): its activation, its parts planned and gathered with its connectors,
its claim checked again and committed, and its assignment held for the root
to put together. What the core does inside each step is `executors.md`,
sections 1 and 5; a brief's plan, placing and gathering are `briefs.md`, 1.4.
This document holds what crosses the engine's edge, and why.

## 1. The engine's pipeline

- **Run preparation is the engine's.** A task due is activated by the
  engine's own timer (section 2); its transcript window is loaded through the
  store's port (`vocabulary.md`, 2.4); its brief is planned, placed, gathered
  and cut with the connectors that serve it (`briefs.md`, 1.4), its
  workspace planned beside it (section 3); its claim is checked again and
  made (section 4); and the claimed run is held for the root to put
  together and hand to the fleet (section 5; `executors.md`, 1, steps 3
  and 4).
- **Readiness is not write permission.** A workspace preflight that waits
  returns the task to due before any connector plans. Ordinary run
  readiness starts another preparation with a fresh verdict. A refusal
  of modification still reaches the planner; if the run's required
  workspace cannot be prepared, its hold names the workspace, not a
  failed effect (section 3).
- **The root takes no step of it:** it answers no readiness, no workspace
  and no claim. It fires the engine's timers under its own admission, as it
  fires any (`vocabulary.md`, 2.1), routes the asks and answers of the
  connectors' port by number (`vocabulary.md`, 2.5), and puts the claimed
  run together once the engine holds it (section 5).
- **Why inside:** the three roots answered a run's preparation three ways,
  each step a round trip the engine had to trust and fence. What a root
  added was facts the engine keeps itself, its start opened and not
  stopping, and, in temper's root alone, its byte budget, which is the
  root's admission of new work (section 2).

## 2. Activation, by the engine's timer

- **A task due waits in the engine's due set** (`executors.md`, 1): the
  decision that makes it due starts nothing of its run, and keeps it due, as
  the engine keeps one it has no room for.
- **`Timer::Activate`** is one of the engine's timers. It is due, at the
  engine's clock, while its due set holds a task it could start preparing
  now, as the core's `due_ready` judges today (its admission, a free load for
  an agent with a window to load, a worker with room for a job), and never
  else, so that a root firing it always takes a task off the due set. `fire`
  with it takes the next due task in the order the core's `take_due` keeps
  (a procedure's task before an agent's or a job's, then a goal's task before
  a task of no goal, a lower goal priority, an earlier due time, a lower task
  number) and activates it in that decision, as `Event::Activate` with
  `ready` did.
- **A procedure's step before a run.** A procedure's step takes no load, no
  window and no worker, and what it sends belongs in the wakes it feeds: a
  goal's closer relays its close change's failure list to the goal in the
  step its close's hold makes due, and the goal, made due by the same hold's
  escalation, must see that list in the wake that sees the escalation
  (`temper/docs/design/domain/forge/change/repairs-releases.md`, the close
  check's *Refused*). An activation decided at once ran every procedure's
  step in the decision that made it due; the due order keeps that, taking
  every due procedure's task, each one decision, before any run's.
- **A procedure's step is offered at its hand-off.** The tasks child fences
  a step's offered inbox, and drops a wake retained for changed facts, in
  the decision that asks the step of its owner (the timer's fire), from the
  context it hands over, never in the decision that makes the task due: a
  step not yet asked reads the facts and the inbox as they stand when it is
  asked, so a fact changed or a word arriving while it waits is its own, and
  only one changed after the hand-off is coalesced into a further step
  (`../tasks/lifecycle.md`, 3). A restart reoffers a due step so already.
- **New work.** `Timer::Activate` starts new work (`Timer::new_work`): under
  `Admit::Finishing` it is not due, and it waits while the engine stops. A
  root admits it as it admits any new work, passing `Admit::Finishing` to
  `due` and `next_deadline` wherever it holds new work back: at its
  watermark, and in temper's root while its byte budget is full
  (`temper/docs/design/domain/root.md`, 4.1). It comes first among the
  engine's timers, as a root took a due task before its timers today.
- **What goes:** `Now::Activate`, `Event::Activate` and its `ready`; the
  roots' calls of `Core::take_due` and `Core::due_ready`. Whether an
  activation is due is `due`'s and `next_deadline`'s answer, as for any of
  the engine's timers.
- **Why a timer:** an engine acts without an input only at a timer
  (`temper/docs/design/draft/jig-domain-api.md`, 4.1), so a task left due for
  want of room starts once room frees, with no root polling for it; and a
  root's admission is read where it fires a timer, which a step can't read.
- **Why never in the decision that makes it due:** in that step the engine
  can't know whether its root holds new work back, and starting there would
  pass a full byte budget. Today's echo of `Now::Activate` ran an activation
  in that decision; it now runs one decision later, at the timer. What a
  root does for the release or the due reason itself, and not for the
  run, stays in that decision: temper's forge saves a released change's
  release record in the commit that releases its task
  (`temper/docs/design/domain/root.md`, 4.1).

## 3. Its workspace, planned with its brief

The connectors that plan are asked once per preparation, as `briefs.md`, 1.4
says, and each answers its brief's sections and its workspace together: what
the host is to prepare for the run from the resources its task names, with
the writes, holds and credentials it needs, once the holds it waits on are
taken (`../connectors.md`, section 10).

```rust
// jig-domain-contract's parts: 1.4's shapes of briefs.md, grown
pub struct Preparation {
    /* briefs.md, 1.4's fields, and: */
    pub attempt: u64,                      // the run's attempt, which its claim takes
    pub executor: ops::Executor,
    pub spec: ops::Spec,
    pub saved: Box<[resources::SavedResource]>,
}
pub enum Up {
    Planned { task: u64, sections: Box<[Section]>, workspace: Workspace },
    /* briefs.md, 1.4's other answers */
}
pub enum Workspace {
    None,                                  // nothing for the host to prepare
    Items(Items),                          // held under its token until taken or dropped
    Unprepared,                            // the task names a workspace this connector can't prepare
}
pub struct Items {
    pub token: Token,                      // unique among the parts its connector holds for the task
    pub size: u32,                         // the most bytes it hands over for the assignment
    pub writes: Box<[effects::Write]>,     // each resource the run writes, with its writer hold
    pub holds: Box<[resources::Name]>,     // the writer slots the claim takes for them
    pub optional: Box<[OptionalWrite]>,    // writes the workspace can do without
    pub credentials: Box<[u32]>,           // the application's credentials they need, by number
}
pub struct OptionalWrite {
    pub write: effects::Write,
    pub hold: Option<resources::Name>,     // the writer slot only this write needs
}
pub struct PartRef { pub connector: u16, pub part: Token, pub size: u32 }
pub enum Ask { /* briefs.md, 1.4's, but: */ Drop { task: u64, part: Token } }  // a section or a workspace
```

`effects::Write` moves down from `jig-domain-authority`, still named
`authority::Write` there; the declaration's `sections` becomes `plans`
(`../connectors.md`, section 2), since a connector may plan a workspace and
no section.

- **The context grows** by what a workspace stands on: the run's attempt,
  fresh from the run family as its preparation begins, which its claim
  takes; its task's executor, spec and saved resources
  (`../tasks/README.md`, section 3). A connector reads its own records beside
  it, never the core's.
- **Before `Plan`, the engine checks run admission without writes,** with
  the same available funds and readiness as activation. A wait discards
  the preparation and returns the task to due without a retry; the next
  activation prepares afresh, with no cached verdict. A hard admission
  hold keeps its own cause. A plan carries `Allow`, or `Refuse` for a
  charter that forbids modification, never `Wait`. This does not admit
  any write: the workspace's writes are checked below.
- **A job plans too.** A job's preparation asks `Plan` at its activation,
  with no documents, no core sections, no slots and no budget. It places no
  brief: the sections its plans name are dropped.
- **Kept and checked as a workspace's answer was.** The engine keeps each
  plan's workspace with its brief until the run is prepared, and checks the
  workspaces, joined in connector order, where it checked a workspace's
  answer: an agent's once its brief completes, a job's once every plan is
  in. A plan answered `Unprepared`; writes, holds or credentials past their
  bounds together (`authority.writes`, `tasks.holdings`,
  `accounts.credentials`); or a job's workspaces past `Limits::run_bytes`
  together: each holds the task (`Hold::Effects`) and ends the preparation.
  The hold keeps a bounded preparation source naming the run's required
  workspace, not a failed effect (`../tasks/lifecycle-holds.md`, 1).
  Otherwise the writes go to the run's admission, the credentials to its
  grants and its readiness, and the holds to its claim's writer slots
  (`executors.md`, 1, steps 1 to 3, and 5). Those slots are checked
  there too, against the tasks child's admission of a claim: a hold
  whose slot its task can never take holds the task (`Hold::Effects`)
  and ends the preparation, its source's words naming the task holding
  the resource, or that none does, and the resource
  (`../tasks/holds.md`, 3); a slot taken or the writers' room full
  leaves it to the claim, which waits or pauses as section 4 says.
- **A write the run can go without** is judged there too, each on top of
  the required writes, in plan order, and counted with them in the bounds:
  one admitted joins the run's writes, its hold its writer slots; one
  refused is dropped with its hold and holds nothing, and the claim tells
  its connector so (section 4). Temper's forge names a run's branch push so,
  and a run its grants don't let push gets a read-only checkout, not a hold.
- **Named, never copied.** The engine holds a workspace by its `PartRef`,
  its connector, its token and its size, and names it so with the run it
  prepares (section 5): the root takes it from
  its connector as it puts the assignment together (`../root.md`, section
  7). A connector holds each workspace it planned until it is taken or
  dropped.
- **Dropped with the plan.** A workspace is dropped (`Drop`, naming its
  token) wherever a section is: a plan out of bounds or from a connector the
  engine awaits no plan from, a preparation ended before its run is
  prepared (`briefs.md`, 1.4). A plan out of bounds that carries `Items`
  holds the task (`Hold::Effects`) too, since its run can't go without it.
- **What goes:** `Now::WorkspaceRequest`, `Event::WorkspacePrepared` and the
  workspace's flight; `Event::ClaimPrepared`'s `writes`, which the plans'
  holds carry; the bytes `Ask::JobClaimed` carried for a job's workspace,
  which it names by `PartRef`.
- **Why one plan:** a connector knows at once what a run's resources give
  its brief and its host (temper's forge selects both from the same
  repositories), and the holds a workspace waits on are its plan's waits
  (`briefs.md`, 1.4, *A plan may end later*).
- **Why one workspace per connector:** what a connector gives a host is its
  own type, encoded its own way (`../hosts/README.md`, section 6); the engine
  needs only its token and size and what it costs, its writes, holds and
  credentials, which it judges together.

## 4. The claim, checked again as it is made

The engine makes a run's claim itself, in the decision its workspace passes
its checks (section 3), with no answer of the root's between them.

```rust
// jig-domain-contract's parts, beside section 3's
pub enum Ask {
    /* … */
    // `optional`: in the workspace's `optional` order, true where the write was kept
    // `request`: the claim's flight (`continuations.md`, 3), which the answer names
    Claim { request: Token, task: u64, attempt: u64, part: Token, optional: Box<[bool]> },    // ◆ take what this workspace holds, answered by Up::Claim
    Claimed { task: u64, attempt: u64, part: Token, optional: Box<[bool]> },  // · the run is claimed with it
}
pub enum Up {
    /* … */
    Claim { request: Token, part: Token, taken: bool },
}
```

- **Its workspaces' connectors are asked first.** The engine asks `Claim` of
  each connector whose plan gave the run a workspace, in connector order,
  and each answers within the decision: `taken`, once it has taken what the
  workspace holds in its own system (temper's forge names the repositories
  and takes its own holds), or not, where what it planned on has changed
  since its plan (a hold another task took, a head it can't record, a table
  full). One answering not taken refuses the claim.
- **Then the engine's own facts, again:** the task's preparation still
  current, its facts read afresh, and the run's admission with every
  planned write, its spend, accounts and placement those its proof holds
  (`executors.md`, 1), as today's check of a prepared claim; then the tasks
  child's claim, with the plans' holds as its writer slots, within the
  restart's room (`claim_fits`).
- **A claim not made** leaves nothing behind but what the connectors took,
  which a refused claim kept today too: every section and workspace planned
  is dropped. A claim refused by a connector pauses the preparation, no try
  spent (`claim: refused`, as `Event::ClaimRefused` did); a task whose facts
  moved waits and is due again, with no retry timer; the tasks child's
  refusals and writer waits take their routes as today, but for a
  refusal of the claim's writes that names no capacity: that one holds
  the task (`Hold::Effects`), no try spent, as section 3's check would
  have, since it can't pass until someone acts (`../tasks/holds.md`, 3).
  None reaches the root.
- **A claim made** is told to each connector asked, `Claimed`, in the same
  decision, so it records its run as the writer of what it took (temper's
  forge `Claim`, which followed `Ask::ClaimDone` and `Ask::JobClaimed`
  today); then the engine holds the claimed run for its root (section 5).
- **What goes:** `Now::RunPrepared`, `Event::ClaimPrepared`,
  `Event::ClaimRefused`, `Now::RunPreparationFailed` (whatever a root kept
  for a preparation its connector keeps, and drops when asked), and the
  connector side of `Ask::ClaimDone` and `Ask::JobClaimed`. `ops`'s check of
  an assembled charter before the claim goes with them: a claim is no
  longer the root's to refuse, and an assignment whose charter does not
  encode ends its attempt failed as invalid where its host is given it, as
  `jig-test-service`'s workers end one; charters' sizes are checked at
  configuration (`decoding.md`, 8), so none fails for its size.
- **Why a judgement first:** a connector takes what a workspace holds as
  the run is claimed, and may find it gone; the claim must not commit
  without it. Today the root took it at `Now::RunPrepared` and refused with
  `Event::ClaimRefused`, which was routed behind the root's own
  `Event::ClaimPrepared` and so did not stop the claim; asked within the
  decision and before the claim, the refusal does.
- **Why a workspace refused pauses the run rather than being cut:** a run
  goes with all of its workspace or not at all, so a workspace whose
  connector can't take it holds the claim back, as a refused claim did, and
  the next activation plans afresh.

## 5. The claimed run, held for the root

- **One output,** `Peer::Hosting(Assemble::Claimed(..))`, held in the
  claim's decision (`peers.md`, 4): the task, its attempt, its workspaces
  by `PartRef` in connector order, and its run. `ClaimedRun::Agent`
  carries the assignment with its brief's placed sections and its
  settled calls, together with the fleet's kinds and version. No root
  reads the settled calls from the core. `ClaimedRun::Job` carries the
  job's kind, spec, deadline, result bound and grants, its workspace
  named and not copied. The journal releases the output once the claim's
  commit is durable (`decisions.md`, 1.2).
- **Put together by the root, in one function:** each root has one
  `assemble`, through which an output that names a connector's parts goes
  on its way into the journal: it takes each section and workspace from
  the connector that keeps it, a section no longer held going in as
  missing (`briefs.md`, 1.4), and returns the root's own output
  (`../root.md`, section 7). For `Assemble::Claimed` that output is the
  run put together, which the root gives back to the engine as
  `Event::Hosting(Hosting::Assembled(..))` (`vocabulary.md`, 2.7). The engine
  keeps it and starts it on its fleet, the claim being durable by then,
  and holds its assignment for the host the fleet places it on.
- **Why one output for both executors:** an agent's run and a job's are
  both a claimed attempt whose parts the root puts together and whose start
  waits for the claim's commit; one output keeps one route and one
  function in every root, and the fleet's kinds tell them apart.
- **Why held, and why given back:** a run's start may leave only once its
  claim is durable (`executors.md`, 1, step 4). The engine keeps an
  assignment until a host takes it, a job's until its end is acknowledged,
  and forgets one the fleet never started. The hosting peer's
  `Assemble::Dropped { task }`, marked now, tells the root to forget
  what it keeps beside it. The root puts the run together at its claim,
  not as its assignment leaves for its host, since the
  fleet's start needs the workstream that only a workspace's connector
  knows (`vocabulary.md`, 3).

## 6. Later

- Nothing: what a run may modify (`temper/docs/design/draft/jig-domain-api.md`,
  6.6) is the preparation's run-wide verdict and its workspace's writes it
  can go without (sections 3 and 4), and no root asks the engine whether a
  run may push.
