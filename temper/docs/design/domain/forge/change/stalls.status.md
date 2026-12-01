# stalls: status

2026-12-01. Where the tree's code lags or departs from [stalls.md](stalls.md).

- **Not yet:** 1, *A fresh head counts afresh*: a release's re-entry onto a moved head takes it without counting the stall afresh, so a change released long before its head moved is held at once at that head (`temper-engine-domain-forge-change/src/domain.rs`, `reentry`). [in flight: change 28340]
- **Not yet:** 1, *A release's wait is bounded*: a released change whose step never runs makes no wait decision, so its stall never holds it (`temper-engine-domain-forge/src/domain.rs`, `release_change`). [in flight: change 28338]
- **Not yet:** 1 and 3: a `Stalled` hold names neither the step nor what it waits on, and a goal's landing can sit at updating with no hold (`temper-engine-domain/src/route/forge_route.rs`, `hold_change_decision`; `temper-engine-domain-forge-change/src/domain.rs`, `updating`).
