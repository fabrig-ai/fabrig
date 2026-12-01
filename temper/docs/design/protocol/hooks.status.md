# hooks: status

2026-12-01. Where temper's code lags or departs from [hooks.md](hooks.md).

- **Not yet:** 4.2, 4.3 and 5: `JobSpec` still has `find`, marked `droppable`, which the engine sets on every merge and close job and the worker reads past. [in flight: change 29955]
