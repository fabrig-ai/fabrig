# The forge connector

## Purpose

How temper drives a forge, Forgejo or GitHub, as a connector on jig's
contract: it keeps what the forge holds of live work, makes temper's
writes once, takes a change from produced to landed, closes goals,
projects them as issues, and reads each project's `.temper/` as the
revision that governs how it runs. It serves the engine's root, agents'
forge tools and the clients' forge pages. Parts with maps of their own:
a change's procedure, [`change/README.md`](change/README.md); adopting
repositories and forges, [`adoption/README.md`](adoption/README.md);
what reaches a person, waits and follows,
[`attention/README.md`](attention/README.md).

## Ideas

- **Resources and holds:** `forge HOST OWNER REPO`, then a branch, a pull
  or an issue. Each branch temper makes sits under the repository's
  prefix and its tree's root (`temper/<root>/c|s|l|g|p|o|r<task>`), held
  by the task it is named after; landing branches, pulls and issues are
  shared, merges into a branch ordered by its queue.
- **Live work from the store:** a working set of the live tasks'
  resources alone, kept up by skein's forge client by listing what
  changed, sooner on a webhook's hint; polls fall back to `fallback`
  while deliveries arrive. A decision on a forge fact takes its own
  fresh read; a branch nothing has pushed waits on its push.
- **Effects:** every write is an outbox entry, made by the client one at
  a time per lane, keyed, and found again by its recovery class after an
  uncertain failure. Each kind needs its own grant; none implies another.
- **temper's own writes:** one record per branch of every write that
  moves a head or a pull's state; a read is judged against it, so
  temper's writes are never drift and a view behind them is a wait.
- **Room:** a write that finds the outbox full waits in one line, by
  place, and decides afresh when asked; an agent's call is answered
  `Unavailable` at once.
- **Landing rules are requirements** (CI, up to date, gates, approvals),
  judged from the forge's facts at the merge's exact head.
- **Queues:** one per landing branch, by priority then readiness, aging
  past `queue_window`; only the first is updated and merged, and keeps
  the turn until it lands or leaves. A project landing by turn has
  trains instead ([`../README.md`](../README.md)).
- **Updates are lazy and mechanical:** the forge merges the base in,
  only where rules ask up to date, when the change is first, about to
  run, or behind at its check; an agent only resolves a conflict.
- **Topics:** landings on a branch, CI on a head, a pull's state,
  participating objects, findings, a chat's copy, a goal's documents.
  News is a hint; a landing wakes a goal only where it overlaps its work.
- **A goal's own branch** `g`, chosen by its plan, made at its base's tip,
  written by its changes and its design writers (Markdown pushed straight
  to g), and landed whole by the goal closer, procedure 6: close, land,
  report, each a delegate change.
- **Issues:** one per goal, a projection never read back: the goal, its
  plan and milestones as comments, bounded, never holding the goal.
- **Reds:** failures a goal's branch carries, recorded and ended by the
  goal's run (`red`), bounded per goal, read by each check at its start
  and ended by what lands; tests that pass only when run again are filed
  as `flake` findings.
- **A check's judgement:** one function classes an outcome as refused,
  the runner's, broke or passed; only a refusal is the change's.
- **Releases find first:** a resource and its owner are found before
  anything is written for it; already released counts as released.
- **Catching up:** at the opening, fresh reads and the settle of restored
  entries run together; a repository's procedures wait on its own reads.
- **The repository revision:** the home's `.temper/` read at its landing
  branch's tip, judged, and moved only by a landing; a failed read keeps
  the last good one, and with none the stock runs. A change touching
  temper's method waits for temper's check of the tree that will land.
  Guards (landing rules, the owners' sign-off, classes, rules by path)
  come from that revision, never the change's own. Which paths a change
  touches is a bounded walk of two trees; past its bound it is unknown,
  and every guard stands. Standing roles follow `.temper/roles/`.
- **Warm jobs:** each move of a landing branch sends a warm job to each
  linked worker, one at a time per worker and repository.
- **A dependency** (kind 13) is shown beside follows; nothing moves on it.

## Invariants

- Nothing people write on temper's objects is an input, but CI, a
  counted person's review, drift, findings' labels and a link's evidence.
- Pushes are fast-forwards and merges are made at exactly the decided
  head; no branch is forced and no write is made twice.
- A full outbox is a wait, never a hold or a failure.
- A goal's own branch is never shared: a second goal is refused.
- No guard comes from a change's own trees; an unknown walk keeps them.
- The vocabulary crate names no `Domain`; policy crates keep no state.

## Edges

- **jig:** the connector contract (resources, holds, symbols, effects,
  topics, procedures), person tasks for asks, waits as the core's records.
- **skein:** `skein-forge` (calls, answers, hints) and
  `skein-forge-client` (working set, budget, lanes, recovery).
- **The root** (`temper-engine-domain`) routes events and requests, finds
  a caller's person, and keeps the core's side of a decision.
- **Workers** push under holds, take checkouts and warm jobs, and write
  the check's files; landing by turn and after-landing tiers are the
  domain's ([`../README.md`](../README.md)).
- **Protocol:** `.temper/` formats, store families, limits and settings
  ([`../../protocol/README.md`](../../protocol/README.md)).
- **Clients** read the forge's documents and parts: changes, queues,
  repositories, issues, follows, bases.

## Decisions

- An update merges, never rebases: the branch only moves forward.
- Each change lands into its base by default; a goal's own branch is a
  plan's choice, for work checked or dropped whole.
- The writes record is the connector's, not the client's: it names
  temper's senders and decides drift, which is policy.
- The first in a queue keeps its turn through its update and CI, so no
  CI run is wasted by a change overtaking it.
- Guards from the base, so a loosening meets what it loosens.
- Mechanics are code, judgement is an agent's: no LLM updates, merges,
  waits or polls.
- Issues are projections, not procedures: they hold no task and no goal.

## In the code

- `temper-engine-domain-forge`: `Domain` with `step`, `resume`, `fire`;
  `adoption`, `topics`, `closer`, `reds`, `follows`, `landing`, `tiers`,
  `temper_revision`, `standing`, `room`, `domain/writes`.
- `temper-engine-domain-forge-vocabulary`: what crosses the top's edge
  (events, requests, documents, records, limits, settings, views).
- Policy, stateless: `-change` (procedure and queues), `-landing` (by
  turn), `-issues`, `-tiers`, `-closer` (the closer's reports).
- `temper-engine-domain-forge-setup`: setup coordinator beside the root.
- Worlds: `temper/tests/engine/forge` and the engine domain world's
  `forge_routes`, both on the fake forge.

## Contracts

- [`owners-sign-off.md`](owners-sign-off.md): who may let a change of
  `.temper/` land, and what counts as their word.
- [`check-files.md`](check-files.md): the reds and results files between
  the worker and a project's delivery check.
- `temper/crates/temper-protocol-store-codec/schema/store-v25.schema`:
  the connector's stored families.

## Open questions

- Batching a queue's landings when CI one after another binds.
- Warning both goals of a conflict found before either side lands.
- Unbuilt work and the questions awaiting the user:
  [`unbuilt.md`](unbuilt.md).
