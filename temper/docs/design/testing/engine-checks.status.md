# engine-checks: status

2026-12-01. Where the tree's code lags or departs from [engine-checks.md](engine-checks.md).

- **Not yet:** 5.1, 5.2: `a_failed_capability_refresh_reads_again` is
  still ignored, and `open::exclude` still adds its exclusion for
  `temper_faults::forge::CLOSE_REFUSED` (`temper-engine-forge-world`'s
  `src/open.rs`, `CLOSE_REFUSED_WHEN`) [in flight: change 29588].
