# hooks: status

2026-12-01. Where temper's code lags or departs from [hooks.md](hooks.md).

- **Not yet:** 4.1 and 5: temper's conventions still name `.temper/pre-pr`, and smith runs it in a directory with no `.temper/hooks/` (`temper-engine-smith/src/start.rs`; `smith-domain-run/src/conventions.rs`) [in flight: change 28938].
- **Not yet:** 2.3, 4.2 and 5: the engine fills a merge or close job's `fallback` with the project's `merge_job` or `close_job`, and a delegated change's charter carries the project's `check_timeout_ms` as its checks' bound (`temper-engine-domain-forge/src/jobs.rs`; `temper-engine-domain/src/route/forge_route.rs`) [in flight: change 28940].
- **Not yet:** 4.3 and 5: the worker runs a spec's `fallback` in a checkout with no `.temper/hooks/` (`temper-worker-service/src/worker/jobs/hooks.rs`) [in flight: change 28942].
- **Not yet:** 5: a settings file of any format sets `merge_job`, `close_job` and `check_timeout_ms` (`temper-settings-form`) [in flight: change 28947].
- **Not yet:** 5: the project's landing record, stored and sent, holds `merge_job`, `close_job` and `check_timeout_ms` as fields (`store-v25.schema`, `client-wire-v1.schema`) [in flight: change 28950].
