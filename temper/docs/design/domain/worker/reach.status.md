# reach: status

2026-12-02. Where the tree's code lags or departs from [reach.md](reach.md).

- **Not yet:** 2, 3, 5, 7, 9, 10, 12: the worker spawns every run's agent with no reach (`temper-worker-service/src/worker.rs`, `process_spawn`), no scratch, no per-run environment, and its journal says nothing of a run's reach; no world checks one.
- **Not yet:** 6: no workstream's cache directory beside its workspace.
- **Not yet:** 4, 8: no start resolves or checks a configured path, counts a run's rules, asks skein whether it can restrict, or refuses a run for the fence; no binary hands its arguments to skein's helper's dispatch.
