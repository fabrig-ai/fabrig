# A change

## Purpose

A change task asks for one change to one repository, landed into one
branch, and carries it there: produced, opened, checked, gated, kept up
to date, repaired, merged and verified. It serves whoever needs code
landed: a goal and its closer, a chat, a person at the terminal or the
page, and temper's own jobs (catch-ups, close-outs, written ways).

## Ideas

- **A change task** is a jig procedure task of the forge connector: its
  repository and landing branch, its branch (its own, one handed to it,
  or its requester's goal branch, landed whole), its producer, its LLM
  choices by role, its title and body. Its spec is its words; every
  delegate is given its current spec and rulings.
- **Its producer** is an agent task under the change's charter, or a job
  with no agent: the merge job (a catch-up), the close job (a goal's
  close), the write job (a batch of ways). An opened change has none: it
  takes a person's pushed branch, or an offer "Land this" hands it.
- **The way to landing** is a step machine: producing, opening,
  checking, gating, queued, first, updating, landing, landed, then
  verifying until its tiers clear it. Each step reads one snapshot of
  facts and returns one decision: an effect, a delegate, a wait, a hold
  or an end. A result with a head always moves the change on.
- **Queue or turn:** under its project's queue the change takes its
  turn and merges itself at exactly its head; under the turn it waits
  ready while a landing prepares, proves and lands it.
- **A direct change**, where no rule asks a pull request, CI or up to
  date, opens no pull request and is checked by nothing: its gates read
  its branch, and the land job fast-forwards the branch, leased on its
  tip. Chosen at its making, for its life.
- **Gates** are verdicts at the exact head: an agent's review with a
  lens, a person's approval, a repository's check, a follow's check;
  blocking or advisory. They come from the landing rules and the way's
  recipe. A named review may be capped (`max_verdicts`): its last
  request for changes is owed a verified repair, not another review.
- **Repairs, resolutions, updates.** Red CI, a blocking request for
  changes, a landing gate's failure, `.temper/` faults or an owner's
  request start a repair, its brief gathered from the forge and pinned
  at the head. A conflict starts the merge job, then a resolution for
  what it leaves. A head behind its base, where the rules ask up to
  date, is updated. A runner's fault runs again, up to `reruns`.
- **A hold** is one record: the step held at, one cause of four kinds
  (a bound spent, the forge disagrees, a judgement, a failure), its
  words made once by the root and kept byte for byte, and its time.
  **One release** serves every cause and releaser: it settles what is
  owed, forgets what is stale, resets its cause's allowance alone,
  reads afresh and re-enters at the earliest step the facts support.
- **A stall** bounds every wait on the forge (`stall_ms`), counted from
  the push, the write or the release. At checking an execution clock
  counts CI's running, apart from its wait for a runner.
- **Drift** is a move of its branch or pull request that the record of
  temper's writes doesn't explain: moved, missing, closed, retargeted.
  It holds the change; its own writes never do.
- **Questions go up.** Its producer, repairs and resolutions ask the
  change; it passes each to its requester and relays the answer down,
  deciding nothing. Its requester's words wait for its producer;
  amendments reach live delegates; answers and amendments are kept for
  later work. Notices tell a sender its answer is held or refused.
- **An early start:** with dependencies landing on the same branch, its
  producer starts from the landing tip with their last checked heads
  merged in, while its merge waits for them.
- **No change:** a producer's explicit no-change result, or a head its
  landing branch already contains before its turn, ends it with no
  change; from its turn on, a contained head has landed.
- **Records and room:** `forge.changes` records, live and ended; a
  settled change leaves first when room is needed. Its panel is drawn
  from its record and working set.
- **A branch's path:** the stops a change takes on a branch, derived by
  the engine from the rules, charters, landing and CI, so every client
  draws the same path.

## Invariants

- A step is level-triggered: the same snapshot yields the same
  decision, and a committed pending state asks for no duplicate action.
- No wait on the forge passes its stall without a hold.
- A held change makes no write; a cause found while held changes
  nothing; a release never drops a result, an ask, an answer or a write
  in flight.
- A verdict counts only at the head it judged, an agent's review only
  at its spec revision too.
- A merge is at exactly the checked head, and waits for the change's
  dependencies.
- Each bound (repairs, resolutions, updates, questions, reruns) counts
  apart; only a release of its own cause resets it.
- A failure never reads as no change.
- A completed change cancels its live delegates, then offers its result.

## Edges

- **jig:** the task, its holds and releases, writer slots, the relay of
  questions, amendments and drains.
- **The forge connector** ([`../README.md`](../README.md)): reads and
  writes, writer records, keeping up, briefs and panels.
- **The landing:** prepares, proves and lands under the turn; tiers
  verify after it.
- **The worker:** the merge, close, write and land jobs.
- **Ways** ([`../../ways/README.md`](../../ways/README.md)): recipes,
  gates, charters, `max_verdicts`.
- **Clients:** the panel, `change show`, the branch's path.

## Decisions

- A pure, stateless policy stepping snapshots; the connector owns and
  commits state: restart-safe and testable alone.
- One hold record, not a stack or a release per cause: a release reads
  everything afresh.
- Hold words kept, not rebuilt: what made them is gone by a later step.
- Lazy updates: only where the rules ask up to date, for a head already
  behind at checking, before a repair or resolution, and at its turn.
- A runner's fault runs again rather than being repaired.
- A person's approval wait is a read under Needs you, not a task or a
  hold: the rest of the branch lands meanwhile.
- Questions route `up` alone; `foreman` is retired.
- A direct change lands by the worker's leased push: Forgejo moves a
  branch only by merging a pull request.
- Base first: a head behind is updated before CI's wait; a replaced
  head's run follows the repository's CI settings.

## In the code

- `temper-engine-domain-forge-change`: `step`, `Change`, `State`,
  `Facts`, `Decision`, `Cause`, `release`, `relay`, `pass`, `Clock`.
- `temper-engine-domain-forge`: the change's row, briefs, gates
  (`standing`), panel and items.
- `temper-engine-domain-forge-vocabulary`: `change_words`,
  `hold_words`, `relay_route`, `routing` (parameters), `change_way`.
- `temper-engine-domain`'s `forge_route` and
  `temper-engine-domain-procedures`: starts, holds, relays, delegates.
- `temper-engine-domain-ways`' `path`: a branch's path.
- Worlds: `temper/tests/engine/domain` (`forge_routes`) and
  `temper/tests/engine/forge`.

## Contracts

None of its own. The stored change is in
[`store-v25.schema`](../../../../../crates/temper-protocol-store-codec/schema/store-v25.schema);
its client view in
[`client-wire-v1.schema`](../../../../../crates/temper-client-protocol-wire/schema/client-wire-v1.schema).

## Open questions

- A turn's candidate already in its branch is merged or prepared again.
- A contained head that lands leaves its pull request open.
- An early update counts against `updates`.
- An approval and a check at an amended spec.
- Project-scoped rules on a real forge.
- A gate's live run past the stall; CI a gate waits on.
- A cancelled direct change's work; GitHub's turn.
- A passed-up question whose asker ends; words to a live repair.
- A written change rebased on a moved tip.
- Unbuilt work: [`unbuilt.md`](unbuilt.md).
