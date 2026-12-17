# authority-budgets: status

2026-12-17. Where the tree's code lags or departs from [authority-budgets.md](authority-budgets.md).



- **Not yet:** 1: when the funders table (`tasks.funders`) has no place
  to archive a standing task's old allotment, renewal leaves it in place
  but returns without a refusal.
- **Not yet:** 1: a standing agent task's budget renewed by period (`tasks/standing.md`, section 4).
- **Not yet:** 1: a delegating task whose half is at or below the deployment's minimum for a run takes what it has left, capped, for its run's share; `run_spend` still gives it half [in flight: change 15]
- **Not yet:** 2: `RepairSeed::delegate`, the root-made procedure delegate, refuses a spend of nothing `Funding` with budgets off, where *What off stops* admits it with nothing [in flight: change 41894]
