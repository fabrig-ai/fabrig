# Tasks

## Purpose

The core's tasks: what a task is, how tasks are made, changed and ended,
what they hold, hear and wait for, and how decisions travel up the tree.
The tasks child keeps every live task and is the core's center; the
other children serve it. It serves every executor (agents, procedures,
persons, jobs), the parties who ask through their acts, and the
application, which gives recipes and reads tasks back.

## Ideas

- **A task:** a number never reused, a project, a spec (bounded words,
  typed parameters, resources, ended tasks as inputs), a result contract
  (report, verdict, change, choice, approval, job), a requester (a task,
  a party or the deployment), an executor, an authority, a wake policy,
  and a label and flags fixed at its making. Its title is its name, else
  its spec's first line, and every read names it by that alone.
- **Its record:** common fields and one part, its executor's; the
  executor is read from the part, never from a second field.
- **A batch:** what one decision makes, one task or many with their
  dependencies, checked whole (well formed, no circle of waits, within
  the limits and the creator's authority) and committed at once. A
  party's batch and an agent's are the same, with the same checks.
- **A lifecycle for every executor:** waiting, active, closing, then
  done, failed or cancelled; held for a decision from any of them. An
  agent's active task is idle, due, preparing, claimed, running or
  backing off. Closing settles its run, its delegates, its effects and
  its holds, in that order, before it ends.
- **Kept:** an active task given a pending dependency starts no run,
  asks no effect that waits for dependencies, and ends only failed or
  cancelled.
- **How it ends** (`ended_by`): by its result; by its requester (a
  person's conversation, a person's gathering); by its closer, a
  procedure doing the mechanical work once nothing is left to judge;
  or standing, by a cancel alone.
- **Results** are checked by the run and again as they commit; a failure
  is a result with a reason; raised lines force the result to its
  requester. A result is delivered once and kept.
- **Tries and holds:** a failed run or step is tried again after a
  backoff, within tries per class of failure; past them, or past a
  configured bound, the task is held, and its hold escalates.
- **Placed holds:** an owner's hold, with its reason, on a subtree;
  lifted as one, its tasks released one by one.
- **Resource holds:** write holds and pool slots, taken all at once as
  the task becomes active, or none; delegates write under their
  holder's hold.
- **The inbox:** durable and bounded, every message admitted at one
  entrance: room kept for what may never be refused, hints merged, the
  rest counted.
- **Wake policy and reasons:** data from a closed vocabulary saying
  which kinds wake a task (never, at once, batched, paced); each run
  carries its reasons, which choose its charter's parts and what the
  run is offered.
- **Who reads:** an executor says whether its task reads words and
  questions; what it can't read passes up the tree.
- **Holdings:** work an owner hands a task (a question, a proposal, an
  escalation, kept words, a connector's work), offered by a numbered
  entry, heard by a committed fence, then settled, deferred or owed;
  owed ones are reminded.
- **Deferrals:** a holder puts a holding off until an answer, a task's
  end or, where allowed, a time; six hours at most, then owed again.
- **Proposals and escalations:** what a task or a party may not do
  alone waits for the nearest holder above it whose authority covers
  it, then the requesting party, then the roles the project's policy
  names.
- **Changes:** amendments, cancels, moves and releases by the requester,
  tasks above it and parties with the right; a compound request is one
  decision.
- **Stuck:** a parked task whose every wake is dead, or with none, found
  by a walk when it parks.
- **Standing tasks:** a person's agent task that lives until cancelled,
  its budget renewed each period, its runs grouped in sessions that
  resume, woken by its cadence, keeping its Now.
- **Core procedures:** a recurring task makes its batch each period; a
  gathering is filled by parties and concluded by its requester.
- **A work:** a root made with recipes; each task of it is made from a
  recipe, along an edge its creator's recipe names.
- **Its models:** an agent task's LLM choice (main, sub-agents, account,
  and a `later` for runs after its first activation).
- **Its timeline:** public acts on it and its parts and its tree's
  needs, newest first, keeping only what no other record holds.

## Invariants

- A batch is made whole or not at all; nothing of a refused one exists.
- Nothing becomes a proposal unasked, but a result's follow-ups beyond
  its task's authority.
- A task holds every resource it writes, or none; no new wait closes a
  circle.
- A task ends after its delegates, and done only after its dependencies.
- A failure always says why; a hold's words are never empty.
- A task's label, flags and `ended_by` never change after its making.
- Phase changes are counted in the record; rows are kept per attempt and
  per held phase, never per phase change.

## Edges

- **Authority** answers every check and keeps nothing; this child keeps
  the numbers.
- **The core** routes executors, connectors' news, runs and the store;
  this child knows an executor only as a kind and a reference.
- **People** ([people](../people/README.md)): parties' acts, inboxes and
  person tasks.
- **Engine and hosts** ([engine](../engine/README.md),
  [hosts](../hosts/README.md)): briefs, runs and their transcripts.
- **Connectors** classify news, declare resources and holdings, and
  step procedures.
- **Readers:** clients' documents and lines, temper's ways and goals.

## Decisions

- One record shape in memory, the stored layout untouched: no written
  job, and older builds read newer rows.
- A stored value no part can hold refuses the start, naming the row,
  rather than being dropped.
- A run finishing with its own question open parks, rather than being
  refused at the call, which would need a new crossing to smith.
- A finish while delegates live parks with no try spent; its next run
  isn't told.
- A party's words to a task that can't read them are refused at
  admission, not passed up, so nothing comes back to its sender.
- A person's held messages count in the inbox of the task holding them:
  a person's inbox has no room of its own.
- A gathering is made by a party alone, as a root or a work beneath a
  task; nested gatherings are not admitted.
- A standing task's tries start again with each session.

## In the code

- `jig-domain-tasks`: the tasks child, `Domain` with its `Event` and
  `Request`, `TaskRecord`, `Limits`; batches, holds, placed holds,
  inbox and wakes, questions and holdings, deferrals, sessions,
  cadence, recipes, gatherings.
- `jig-domain-contract`: shared vocabulary (`Phase`, `Executor`,
  `EndedBy`, `Hold`, `WakePolicy`, `MessageKind`, `Recipes`).
- `jig-domain-core`: routing between this child and the others.
- `jig-protocol-store-tasks` and `jig-protocol-store-records`: the
  tasks family's schema and its translation.
- Worlds: `jig/tests/tasks` with `jig-tasks-kit`, and `jig/tests/core`.

## Contracts

None of its own: the stored forms of tasks are the store's, the client's
forms the client's, and its schema is the tasks family's.

## Open questions

- Unbuilt work and the questions awaiting the user:
  [`unbuilt.md`](unbuilt.md).
