# Landing by turn

## Purpose

How a project that lands by turn lands its changes: a merge queue per
repository and branch, each landing a batch of ready changes stacked,
proved at the top by gate runs temper dispatches, and fast-forwarded
into the branch. For such a project it replaces a change's own CI, its
queue, its update and its merge ([the forge](../forge/README.md)), which
stay the way of a project landing by queue, the default. It serves the
goals whose changes land and the people who watch landings in
`temper ctl landing` and the client.

## Ideas

- **The way:** `by = "queue"` or `"turn"` in the home's
  `.temper/landing.toml`, with `batch` and the landing's figures; each
  repository's gates and tiers are its `.temper/ci.toml`'s. A change
  takes its project's way when it becomes ready.
- **A train** is a repository and its landing branch, main or a goal's
  branch. Its one live landing holds it, so no other landing's turn can
  stale its proof. Trains are derived from the landings' phases.
- **Forming** packs a free train's waiting units in queue order (goal
  priority, first ready, aging, task number), up to `batch` changes and
  within each change's share from its work's way (`alone`, the ways it
  shares with, `at_most`, `combine`); the first unit always joins. A
  unit is a change, or changes that depend on each other, and leaves
  whole.
- **A landing** is a forge procedure task jig makes before anything of
  it is saved; its row holds its members in stack order, and a change's
  landing is derived from the live rows by an index rebuilt at start.
- **A round** is one stack from the train's tip read afresh. Its
  prepare, a worker job, stacks each member's head by its `combine`, a
  no-fast-forward merge or a squash with that merge's tree, and pushes
  each prefix to a branch the landing holds; the top prefix is the
  candidate, and the round's own pull request runs from it. A conflict
  the repository's merge hook settles stays in the stack; any other
  sends its member to a resolution, or back to wait behind an earlier
  member.
- **Keys and receipts:** a key is SHA-256 over a versioned encoding of
  the gate, its definition, the candidate's tree less the gate's ignored
  paths and, for a gate that reads the base, the base's tree. A receipt
  is a gate's result under a key, kept per project and reused by every
  landing.
- **Proof by dispatch:** temper alone dispatches a gate's workflow, at
  the candidate. Runner faults retry; a red whose failed tests are all
  known flakes runs once more before its receipt; judgement gates are
  asked of each member's change at its prefix.
- **Search by prefixes:** a red round of several units probes unit
  boundaries, blames one unit, which repairs and leaves, and lands the
  green prefix in its turn. **By test:** where every failed blocking
  gate reported its failed tests, probes run those cases alone, and
  nothing lands on such a probe: the next round proves the green prefix
  whole.
- **The turn** rereads the tip and the heads: a moved head leaves, a
  moved tip makes the round stale, and the landing prepares again,
  keeping its receipts. A candidate touching `.temper/` is judged by
  temper's own check. Then the branch fast-forwards to the proved
  prefix: the round's pull request merged, or, with none, a push leased
  on the base it read. Members land by containment.
- **Liveness:** each step and each start checks that a landing can
  move: its task and members live and its own, its train its own, and a
  wake that can come. One that can't ends with nothing landed, or holds
  with words once something landed.
- **History:** an event per change per step, kept apart from the rows,
  swept by age and count, read by `temper ctl landing history`.

## Invariants

- A train has at most one live landing, and only it moves the branch.
- A receipt comes only from a run temper dispatched for that key and
  saw end at that exact candidate; a receipted key never runs again,
  but where a repair superseded its failed receipt.
- No row or branch hold names a landing task jig never made; a start
  ends a live row whose task jig doesn't hold.
- The turn merges fast-forward only, at a proved prefix; no gate runs
  in it, and nothing is forced.
- A round at preparing reads whether its prepare lives, answered or is
  absent; the policy's marks record intent, never admission.
- Every wait names what it waits on and has a wake: an effect's answer,
  a member's step, a release, or a deadline; a wait on the forge holds
  past the stall.
- A member leaves with its unit and keeps its place in line; members
  below it keep their prefixes and receipts.
- The asks a landing hands a change queue on it, one of each kind,
  `Landed` first and never dropped.
- An event is written by the decision that changes what it records; a
  retry writes none.

## Edges

- **[The forge](../forge/README.md)'s change procedure** makes a change
  ready, judges it at its prefix, repairs and resolves it; the queues'
  order is its.
- **jig's core** makes the landing's task, delegates the prepare job,
  and holds and releases it.
- **[The worker](../worker/README.md)** runs the prepare job and the
  merge hook; never an agent.
- **[Ways](../ways/README.md)** give a change's share and `combine`.
- **[After landing](../after-landing/README.md)** runs tiers on the
  landed branch and blames reds through the landing log.
- **The client and ctl** read landings, receipts, waits and history.

## Decisions

- A batch proved once at its top, not each change's CI: one proof
  covers the batch, and the train keeps it fresh.
- Keys over filtered trees, not commits: a receipt survives a restack
  that leaves its tree as it was.
- Only temper's dispatch makes a receipt, never a status another wrote.
- Fast-forward to the gated commit, not a merge in the repository's
  style: the branch holds exactly what was proved.
- A several-unit red searches rather than ending: the green part lands.
- A probe by test lands nothing: its green is not the whole gate's.
- The policy keeps nothing and returns one decision a step; the forge's
  top keeps the rows and effects.
- Forming reads stored state alone, so a start forms as the running
  engine did.
- Turn is refused on GitHub: its turn is not built.
- History apart from the rows, loaded on demand: rows stay small.

## In the code

- `temper-engine-domain-forge-landing`: the pure policy (`step`,
  `Landing`, `Facts`, `Decision`, `Phase`, `Hold`, `Stuck`), keys
  (`key`, `definition`) and run verdicts (`judge`).
- `temper-engine-domain-forge`: `landing` (rows, members, settings,
  `.temper/` checks), `forming`, `landing_proofs`, `landing_history`,
  `history` and `landing_log`; `temper-engine-domain-forge-change`'s
  `Way`.
- `temper-engine-domain`'s `landing_route`; `temper-engine-domain-translate`'s
  `landing_policy`, `landing_result` and `prepare`.
- `temper-protocol-temper-dir` reads `.temper/landing.toml`.
- The engine world's `forge_routes` suite lands by turn on the fake
  forge.

## Contracts

- [`forge.md`](forge.md): what a landing writes on the forge.

## Open questions

- Reviews in a landing: before forming, as now, or on the candidate.
- A judgement gate's key as a patch id of the member's diff, rather
  than clean merges alone.
- A gate for a goal's branch's train: none until a project names one.
- A merge raced by a push waits out the client's tries before its round
  ends; a typed answer for Forgejo's `500`, or a pending merge withdrawn
  once stale, would end it at once.
- Unbuilt work: [`unbuilt.md`](unbuilt.md).
