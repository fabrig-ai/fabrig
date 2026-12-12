# results: status

2026-12-12. Where the code lags or departs from [results.md](results.md).

- **Not yet:** 2, 3 and 6: `tools/tiers/results.py` and its tests; 4, step 1: `.forgejo/workflows/tier-main.yml` uploads no `results.xml` [in flight: change 39934]
- **Not yet:** 4, step 2: the runner's `$CI_TIER` writes no `results.xml`; its keeper applies it outside this repository.
- **Not yet:** 4, steps 3 and 4: dev.fabrig.ai runs no build that reads a tier's `results`, so fabrig's `.temper/ci.toml` names none for the tier `after`.
