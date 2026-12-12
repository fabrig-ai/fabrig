# design: status

2026-12-12. Where the fuzz run's code lags or departs from [design.md](design.md).

- **Not yet:** 2 to 8: the run fuzzes nothing. It checks each target's seeds once, in one build that is both AddressSanitizer's and coverage's, sums their coverage, and flags a failure by a category alone, stopping the run there. The table has no `dictionary` or `max_len`; `--jobs`, `--corpus` and `--seeds-only`, the fuzzing, the replays, the minimising, the signatures, the gaps and section 7's files are not built, and `--seconds` is capped at 600. [in flight: change 40228]
