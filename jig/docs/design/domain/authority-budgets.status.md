# authority-budgets: status

2026-12-04. Where the tree's code lags or departs from [authority-budgets.md](authority-budgets.md).

- **Not yet:** 2: the switch kept in the deployment's row, a fresh store taking `Config`'s `budgets`, a row written before reading on, and an owner's `SetBudgets` setting it and moving every `me` [in flight: change 33367].
- **Not yet:** 1 and 2: no check reads the switch: off, spend is still judged, `run_spend(rules, budgets, authority, numbers)` is not yet its signature, a run's spend is not yet the cap, figures cannot pass a budget, and switching off releases no hold and moves no proposal [in flight: change 33371].

- **Not yet:** 1: when the funders table (`tasks.funders`) has no place
  to archive a standing task's old allotment, renewal leaves it in place
  but returns without a refusal.
- **Not yet:** 1: a standing agent task's budget renewed by period (`tasks/standing.md`, section 4).
- **Not yet:** 1: a delegating task whose half is at or below the deployment's minimum for a run takes what it has left, capped, for its run's share; `run_spend` still gives it half [in flight: change 15]
