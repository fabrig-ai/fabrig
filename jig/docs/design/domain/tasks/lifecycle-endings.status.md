# lifecycle-endings: status

2026-12-15. Where the tree's code lags or departs from [lifecycle-endings.md](lifecycle-endings.md).

- **Not yet:**
  - 3, *Also when its last awaited thing ends while it is idle*: a raised last result doesn't wake its task, and its closer is made with no run [in flight: change 41086].
  - 2: a standing task: no `NothingAwaited` notice, a finish parked, its `standing` ending (`standing.md`, section 2).
