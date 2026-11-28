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
  and cut with the connectors that serve it (`briefs.md`, 1.4); then its run
  is claimed and handed to the fleet (`executors.md`, 1, steps 3 and 4).
- **The root takes no step of it:** it answers no readiness for an
  activation. It fires the engine's timers under its own admission, as it
  fires any (`vocabulary.md`, 2.1), and routes the asks and answers of the
  connectors' port by number (`vocabulary.md`, 2.5).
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
  (a goal's task before a task of no goal, a lower goal priority, an earlier
  due time, a lower task number) and activates it in that decision, as
  `Event::Activate` with `ready` did.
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
  in that decision; it now runs one decision later, at the timer.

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
    pub credentials: Box<[u32]>,           // the application's credentials they need, by number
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
  Otherwise the writes go to the run's admission, the credentials to its
  grants and its readiness, and the holds to its claim's writer slots
  (`executors.md`, 1, steps 1 to 3, and 5).
- **Named, never copied.** The engine holds a workspace by its `PartRef`,
  its connector, its token and its size, and names it so with the run it
  prepares (`Now::RunPrepared`, `Ask::JobClaimed`): the root takes it from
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

## 4. Later

- **What a run may modify,** as a value of the preparation context
  (`temper/docs/design/draft/jig-domain-api.md`, 6.6): temper's forge asks
  the engine whether a run may push to a branch
  (`Core::connector_run_write_admit`), a judgement over the task's grants
  and the implication table of its connectors' kinds, which no value of the
  context carries; it stays a call of temper's root until the operations'
  reads (`temper/docs/design/draft/jig-domain-api.md`, 7.2).
