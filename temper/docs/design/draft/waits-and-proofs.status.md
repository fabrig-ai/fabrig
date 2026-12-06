# waits-and-proofs: status

2026-12-06. Where the design lags or departs from [waits-and-proofs.md](waits-and-proofs.md).

- **Design lags:**
  - 3: `jig/docs/design/domain/model.md`, 1 says mechanics are code and judgement an LLM's, and nothing of time, attention or proof.
  - 5: `temper/docs/design/domain/agent/standing.md`, 8 has a role set its own timers and subscriptions; template 7 and `role start` carry no cadence and name no topics.
  - 6: `jig/docs/design/domain/tasks/deferrals.md`, 3 admits an `at` and any task a watch admits; `jig/docs/design/domain/tasks/messages.md`, 3 wakes on a delegate's result by policy alone, with no `wake` mark and no forced result; `jig/docs/design/domain/engine/executors-tools.md`, 1 and `temper/docs/design/domain/agent/agents.md`, 1 offer agents the subscribe family, and `temper/docs/design/protocol/configuration/stock-settings.md`, 1 grants it to a project's people; `temper/docs/design/protocol/wires.md`, 7 holds no contract without it.
  - 7: `temper/docs/design/domain/finding-proofs.md`, 4 doesn't refuse a test the change's head doesn't list, its 16 leaving it open; `temper/docs/design/domain/finding-holdings.md`, 6 lets a holder defer until an instant.
  - 8: `temper/docs/design/domain/finding-holdings.md`, 3 starts a holding at a goal a finding is routed to; the `finding` tool has no `return`; `temper/docs/design/domain/forge/branches-closer.md`, 1 checks no routed finding.
  - 9: the stock charters and `.temper/charters/goal.md` say what 9 lists.
  - 10: `jig/docs/design/protocol/store/records.md`, 1 keeps no delegate's `wake` mark or result's forced flag; `temper/docs/design/domain/agent/standing.md`, 8 and template 7's shape in `temper/docs/design/protocol/configuration/stock-settings.md`, 1 keep no cadence, last cadence wake or named topics.
- **Design departs:** 7, a flake's trials: `temper/docs/design/domain/finding-proofs.md`, 11 runs them by the repository's own `trial` hook in a worker job, bounded by the hook's time and the project's hook ceiling, the hook's exit saying when its budget can't take a trial, and temper keeping the CPU it measures; since a temper tier is a forge workflow with no wall limit or CPU budget of its own (`temper/docs/design/domain/after-landing-runs.md`, 4) and a delivery check's flake has no tier, the project's own tooling counts a trial's CPU in its layer's budget (the goal's designer, 2026-12-06).
- **Open:** none.
