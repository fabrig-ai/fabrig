# stalls: status

2026-11-29. Where the tree's code lags or departs from [stalls.md](stalls.md).

- **Not yet:** 1 and 3: a `Stalled` hold names neither the step nor what it waits on, and a goal's landing can sit at updating with no hold (`temper-engine-domain/src/route/forge_route.rs`, `hold_change_decision`; `temper-engine-domain-forge-change/src/domain.rs`, `updating`).
- **Not yet:** 1 and 3: a step's reads' count starts afresh at an outage's end, the write record's wait doesn't ride an outage, and no hold names the fresh reads (`temper-engine-domain-forge/src/domain/read_session.rs`) [in flight: change 23665].
- **Not yet:** 2.2: the execution clock counts an outage's time to what its last reading saw, and starts afresh at an outage's end (`temper-engine-domain-forge-change/src/clock.rs`, `Clock::observe`) [in flight: change 23668].
