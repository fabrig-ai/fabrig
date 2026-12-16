# warm-bases: status

2026-12-16. Where the design lags or departs from [warm-bases.md](warm-bases.md).

- **Design lags:**
  - 5.1: `../domain/after-landing-runs.md`, section 2 follows a landing branch only for its tiers; jig's `domain/engine/fleet.md`, section 2 places a job on any host that declared its kind, never on a named one.
  - 5.2: `../client/pages/workers.md`, section 1 shows no base on a worker's row.
  - 6: `../domain/worker/checkouts.md`, section 1 and `../protocol/git-operations.md`, 1.1, 1.2 and 1.5 make every workspace from an empty directory, with no copy, no seeded HEAD, no reduced check out and no refresh; `../protocol/git-operations.md`, 1.16 keeps ignored files for a chat's copy alone; `../protocol/configuration/worker.md`, section 2 says nothing of project quotas beside the disk budget.
  - 7: `../domain/worker/checkouts.status.md` keeps its `TEMPER_INTERNAL_WORKSPACE_REUSE` departure, and `../domain/worker/checkouts.md`, section 30 its *A workspace kept past its workstream*.
- **Design departs:**
  - 3.2: a store that holds a base is set aside for another remote's slot where every store nothing borrows holds one, the one warmed longest ago, its base going with it (`../domain/worker/bases.md`, section 2), where the draft never gives one up. The cache's bound is what proves a free slot for every new remote; bases outside it would need a bound of their own, a setting that turns bases off past it. The cache keeps two more stores per workspace than before, its documents' and an update's. Taken by the worker-bases work, 2026-12-16, as the draft's intent holds: a base outlives every store free to take.
  - 4.2: the hook's output is its warm job's output, bounded and told up the link as each job process's is (`../domain/worker/jobs.md`, 2, kind 11), where the draft says the worker's log: `../domain/worker/output.md`, which the draft cites for its bound, is that path, and the job is where its failure is read. The worker's log has a line for each update's end (`../domain/worker/bases.md`, section 6). Taken by the worker-bases work, 2026-12-16.
  - 5.2: the head is fetched and its tree read for the hook before the base is copied (`../domain/worker/bases.md`, 3.2), where the draft copies first and fetches second: a head without the hook costs a fetch and one read of its tree, as 5.1 has it, never a copy. The answer is the one the checked-out files give, since a check out writes the tree exactly. Taken by the worker-bases work, 2026-12-16.
