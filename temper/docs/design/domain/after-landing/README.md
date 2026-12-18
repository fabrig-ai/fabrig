# After landing

## Purpose

What follows a landing: the slower checks, tiers, run on the newest
tip of the branch each follows; a verdict for each landing by test;
and findings, temper's records of what is wrong (a red, a flake, a QA
case, a review's or a person's word), each with one owner, triaged,
repaired and closed by proof. It serves goals, which wait for their
landings to clear or hear their reds, a project's triager and owners,
and the people who read findings in Needs you, ctl and the pages.

## Ideas

- **A tier** is a dispatch-only workflow too slow for a gate, set in a
  repository's `.temper/ci.toml` like a gate, naming its report and the
  branch it follows: the landing branch, another, or the goals' own.
- **Tiers follow their branch:** one run per tier at a time, at the
  newest tip, covering every landing since the last; a tip whose key
  has a receipt is judged by it. A run is a forge procedure task with a
  branch of its own; a person may hold a tier and release it.
- **The verdict:** a green run clears its range. A red one reruns its
  failed tests once, those passing being flakes; failures the previous
  run had are inherited; new ones go to the range's one landing, or to
  the first that fails them, by bisection. A run naming no failed test
  is a fault, never a red; past `failing_tests` they are many.
- **A change lives to cleared,** or, where `[landing]` says
  `wait = "landed"`, ends at its landing; past the project's bound it
  ends landed and uncleared. A tier following goals' branches judges no
  landing: its red is news to the goal.
- **The landing log** keeps, per repository and branch, each landing's
  members, goals and persons until every tier following the branch has
  judged it; blame reads it.
- **A finding** is numbered in its project, with a kind, a severity, an
  area, a proof, a state and a signature, its failing tests and first
  line, by which a flake seen again is counted, not filed twice.
- **Owners:** a project's areas (`.temper/areas.toml`) each have an
  owner; its triager owns what has no area, else the project's owners.
- **A holding:** a finding a task holds is jig's holding, started in the
  decision that assigns it and settled by the act that handles it;
  deferred at most six hours; signalled again every 30 minutes, and
  raised to the owners after six hours unheard.
- **A red finding** is filed as a verdict is kept under `landed`: one
  per landing owning failures, one for suspects, one unblamed; held
  until a run passes its tests; owed by its goals and milestones.
- **The triager's acts:** it sorts each red in words, and code checks
  the act it calls: `blame` moves a blame to a landing the log holds;
  `repair` starts repair work for one repository's findings, judged by
  the project's routine-repair class and capped by `repair_attempts`
  and `repair_deadline`; `escalate` asks a person over a group, holding
  its findings while open, and its answer may start one repair.
- **Claims and proofs:** a change claims findings by lines its commits
  or pull request carry, checked as its push is admitted; claimed at
  its integration into the base; proved by a run, by a flake's clean
  trials from the `trial` hook, or by a person's acceptance. A revert
  ends a claim.
- **Acceptance:** findings routed to a goal hold no holding; its brief
  lists them, and its closer lands only once each is claimed or
  returned, at the head it checked.

## Invariants

- One run per tier at a time; a receipted tip never runs.
- A landing's verdict is its own: red only by failures blamed on it,
  cleared by the first run covering it that blames it nothing.
- An uncleared red finding is never evicted, and its tests file nothing
  more.
- Every finding has exactly one owner, derived, never stored.
- A finding closes only by proof, or by its owner's drop.
- An escalated finding refuses its holder's other acts but `hand`.
- Code never sorts a red; the triager never skips code's check.
- What a verdict posts is kept until posted, so a restart posts each
  status and comment once, in the same words.

## Edges

- **[Landing by turn](../landing/README.md)** and
  **[the forge](../forge/README.md)'s change procedure**: the landings
  judged, a change's `wait`, a gate's flake rerun.
- **jig:** holdings, person tasks, procedure tasks and Needs you.
- **[The worker](../worker/README.md)** sends a delivery's claim lines
  with its admission and runs the `trial` hook.
- **[Ways](../ways/README.md)** and the classes: a repair's way, and
  Decided for you.
- **The domain's milestones** count the reds their goals owe.
- **The client, ctl and the agents' tools:** `finding`, `tier`,
  `read_ci`.

## Decisions

- Tiers follow branches, not landings: one run covers many landings.
- Verdicts by test, not by run: inherited failures blame no one new.
- A flake is told by one rerun of the failed tests, counted, never
  blamed.
- A goal waits for cleared by default; `landed` trades verification for
  speed, its reds becoming findings.
- Findings are temper's records; their issue on the forge waits.
- The triager judges and code checks: mechanics in code, judgement in
  an LLM.
- The holding is the truth, news only wakes.
- A fix is closed by proof, not by a person's word, where a run can
  show it.
- Blame moves only to a landing the log holds, which keeps its goals.
- Tiers run on the forge's runners until workers run jobs.

## In the code

- `temper-engine-domain-forge-tiers`: the pure tier policy (`step`,
  `Record`, `Verdict`, `Blame`) and report reading (`report`,
  `enumerate`).
- `temper-engine-domain-forge`: `tiers` (filing, holds, posting,
  proofs), `findings` (claims, proof, acceptance, backstop, escalating,
  repairing, trials), `reds`, `verification`, `landing_log` and
  `change_claims`.
- `temper-engine-domain-forge-vocabulary`: `findings`, `red`, `tiers`,
  `tier_report`, `verification`, `landing_log`.
- `temper-protocol-member-message` reads trailers; the engine world's
  `forge_routes` hold the stories.

## Contracts

- [`forge.md`](forge.md): what a verdict writes on the forge, and what
  `read_ci` answers of a logged landing.
- [`claims.md`](claims.md): a change's claim lines and their check.

## Open questions

- Blame on a goal's branch: bisected to the merge that brought it, or
  left to the goal's triage.
- Tiers on the forge's runners or on workers.
- When a removed tier's record may leave.
- A claim proved from a tier's results artifact, not its report.
- A test the change's head doesn't list, refused at delivery.
- Severity and area set by the finder, or by the triager alone.
- A review's follow-ups as findings.
- A standing role handing work to another beyond a finding; an area
  across projects.
- Unbuilt work and questions: [`unbuilt.md`](unbuilt.md).
