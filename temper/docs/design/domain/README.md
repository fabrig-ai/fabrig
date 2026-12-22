# temper's domain

## Purpose

temper's domain is the step machines its engine and worker run, with no
I/O: the engine's root, which composes jig's core with the forge
connector, the calendar and the trials; the forge's landings and what
follows them; milestones; the worker's domain; and what temper fills in
of smith's agent. The protocol layer feeds it events and carries out its
outputs; through it, it serves people, their agents and their forges.

## Ideas

- **The root composes:** jig's core, the forge connector, the calendar
  and the trials are its children, and it alone faces the engine's
  protocol layer.
- **It routes and translates; the core decides** what commits, what
  waits, a restart's order and whether an effect may be made. Every
  output leaves through skein's journal.
- **It speaks for the forge,** the one connector: the forge's crates
  name no type of jig's core, and the root makes from what the forge
  says what the core takes (an effect, a verdict, a procedure's step and
  delegates, a hold's reason, a result), and back.
- **Every run is on a worker:** no agent runs in the engine; the root
  speaks jig's hub link to workers, which share the engine's process
  when standalone.
- **Outputs put together by their owners:** an assignment is the core's
  part with the forge's workspace and brief sections. The root names its
  run from the stored deployment, task and conversation, not its attempt.
  At claim assembly the root builds and fits smith's typed charter before
  placement, using endpoint-name sizes and the selected display routes for
  the main and carried models. It hands the fitted charter and those routes
  to the sender, or gives jig a permanent, unpriced refusal. A call's answer
  is the core's part with the forge's.
- **Shared worker parts:** the engine's boundary projects checkout starts,
  access and save destinations from its forge workspace, with addresses
  named by forge, owner and repository. The sending protocol layer binds
  those references; the worker receives resolved checkout addresses. The
  boundary reduces shared terminal reports to engine evidence and
  saved-start tags; those tags stay internal to the engine.
- **Host calls decoded at the edge:** the protocol layer decodes a
  call; the root stages it under a token, checks its shape against the
  core's bounds, and the fleet admits it only from its task's live
  attempt.
- **One store vocabulary,** wrapping the core's and the forge's keys,
  records and ranges; the root has no records of its own.
- **Admitted by a watermark:** new work waits while the root's backlog
  is at its mark; what finishes admitted work is always taken.
- **Restart and stop:** the core's start script runs through the root's
  ports; a stop is heard in every phase, and before the start's mark it
  ends the start at once.
- **Periods from the calendar:** jig keeps no calendar; one span for the
  deployment renews each project's funding period from its first.
- **A milestone** is jig's gathering of goals: its goals are its
  delegates and ask its maker; it ends done once its maker says it is
  whole and every goal has ended; its totals come from jig's records and
  the forge's milestone row; a way's branch lands its goals whole.
- **A goal's provenance:** its `Draft:` and `Chat:` lines, the first of
  each read, by one pair of functions every reader shares.
- **A model's trial:** once an account is usable, the client starts one
  short real task, paid by its person; a row per account, kept in
  memory, ends at the first committed turn, a usage limit, a failure or
  a minute.
- **Only LLMs are counted:** a forge request is load within the forge's
  request budget, never spend.

## Invariants

- The root decides nothing of the core's or the forge's, and keeps
  its settings, children, journal and bounded values in flight.
- No type of the core reaches the forge, nor one of the forge the core.
- The forge's API token, App key and webhook secret never leave the
  protocol layer; a git identity reaches a worker with an assignment.
- A trial's end ends its task, so no second turn is spent, and a restart
  starts no trial.
- A milestone never ends while a goal in it lives.

## Edges

- **jig's core** decides; its gathering, holdings, people and periods
  are jig's.
- **The [protocol layer](../protocol/README.md)** decodes events and
  calls, resolves and encodes smith's charter, and carries out the
  journal's outputs. The engine and worker share workspace and
  terminal-report values, not [worker wire](../protocol/channel.md) records.
- **The [client](../client/README.md)** reads the root's views and
  documents and sends people's acts.
- **The areas below** are its children and their parts.

## Decisions

- No agent in the engine: one place runs agents, the worker.
- The root translates for the forge, not the forge at its own edge:
  temper's forge names no type of jig's tasks.
- Mechanics in code, judgement in an LLM: procedures take work from
  produced to landed; an agent is woken to produce, repair, review or
  resolve.
- What people write on temper's pull requests is not read, but their
  approvals; people act in temper's client.
- The store's fill mark is jig's standard profile's: temper's boxes take
  standard.
- The calendar is temper's, since jig keeps none.
- A milestone's executor is jig's gathering, not a temper procedure: it
  names no system.
- An ended milestone's totals come from the forge's row alone.
- A goal's provenance reads the first line of each kind, since code
  writes its lines first.
- Trials live in memory: a failed trial is a line, not a fact.

## In the code

- `temper-engine-domain`: the root (`Domain`, `step`, `fire`,
  `release`) and its `route` modules.
- `temper-domain-parts`: the hand-written vocabulary for worker parts.
- The engine's parts: `-boundary` (ports, journal barrier, worker-part
  choices and reduction), `-store`,
  `-limits`, `-translate`, `-procedures`, `-settings`, `-reporting`
  (read projections, briefs), `-views` (the forge's read model), `-see`,
  `-room`, `-ways`, `-calendar` and `-trials`.
- The forge's crates, `temper-engine-domain-forge` and its
  `-vocabulary`, `-change`, `-landing`, `-tiers`, `-closer`, `-issues`
  and `-setup`.
- `temper-client-protocol-wire`'s `goal_draft` and `goal_chat`.
- Worlds: `temper/tests/engine/domain` and `temper/tests/one-process`.

## Areas

- [agent](agent/README.md): what temper fills in of smith's agent:
  charters, host tools, result contracts.
- [copies](copies/README.md): an agent's copy of a repository held
  between a chat's turns, and its offers.
- [documents](documents/README.md): a work's documents, what it
  writes for itself or hands on and the project doesn't keep.
- [forge](forge/README.md): the forge connector: adoption, keeping up,
  effects, the change procedure, queues, branches.
- [landing](landing/README.md): landing by turn, a merge queue per
  train.
- [after-landing](after-landing/README.md): tiers, verdicts, findings,
  reds and their repairs.
- [ways](ways/README.md): a piece of work's way and its values.
- [worker](worker/README.md): the worker's root, its runs, checkouts
  and jobs.

## Contracts

- [`goal-provenance.md`](goal-provenance.md): a goal's `Draft:` and
  `Chat:` lines.

## Open questions

- A party's fair share of the watch rooms; default: the whole room.
- What the root keeps between steps; default: it keeps its values in
  flight, each bounded.
- The store's fill mark and a read's bytes from `engine.limits` or as
  constants; default: constants.
- Procedures other than the forge's change; default: none.
- The forge's work done in the root (a run's repositories, brief
  sections, a change's delegates); default: translation in the root.
- A failed preparation's reason on its task's page; default: the fact.
- A public read answering 503 after a project is made: no repair
  without evidence of what holds it.
- A goal a maintainer added to a milestone asks the maker; and the
  forge's milestone rows past 256 a project.
- Unbuilt work and questions: [`unbuilt.md`](unbuilt.md).
