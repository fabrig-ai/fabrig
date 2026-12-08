# reach: status

2026-12-08. Where the tree's code lags or departs from [reach.md](reach.md).

- **Not yet:** 1–7: use the attempt's assigned mode through preparation, spawn and cleanup. Only a confined spawn gets the checked stock paths, attempt grants, worker-local scratch and reach environment; remove custom paths, toolchains, caches and external scratch. [in flight: change 39466]
- **Not yet:** 8–10: prepare and probe the stock fence before admitting work on Linux, and report readiness separately from the attempt's mode and grants. When unavailable, including on macOS, serve unconfined work but permanently refuse every confined assignment before checkout. A later reached spawn failure must not launch unconfined. [in flight: change 39466]
- **Not yet:** 12: worker worlds holding running and preparing attempts across edits in both directions, checking their grants, environment and cleanup; inject preparation, probe and spawn failures and check refusal without fallback. [in flight: change 39466]
- **Not yet:** 12: fake integration through the real settings-to-assignment paths in the box and on the remote channel, and the Linux process story witnessing both edits without restart by reading the same marker. [in flight: change 39467]
