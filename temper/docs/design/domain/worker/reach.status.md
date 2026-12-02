# reach: status

2026-12-02. Where the tree's code lags or departs from [reach.md](reach.md).

- **Not yet:** 2, 3, 5, 7, 9 (each run's line), 10, 12 (worlds): the worker spawns every run's agent with no reach (`temper-worker-service/src/worker.rs`, `process_spawn`), no scratch and no per-run environment, its journal says nothing of a run's reach, and no world checks one [in flight: change 30637].
- **Not yet:** 6: no workstream's cache directory beside its workspace [in flight: change 30645].
- **Not yet:** 4, 8, 9 (the start's line), 12 (focused): no start resolves or checks a configured path, counts a run's rules, asks skein whether it can restrict, or refuses a run for the fence; no binary hands its arguments to skein's helper's dispatch [in flight: change 30649].
- **Not yet:** 5: a run's own directory is made only beneath the default `scratch` in the worker's root; a worker whose `reach.scratch` names another parent refuses each run's spawn (`temper-worker-shell/src/worker/reach.rs`, `prepare`) [in flight: change 30677].
- **Not yet:** 12 (after landing): `process-temper` has no story of a run's reach, and smith's fake program runs no command [in flight: change 30652].
