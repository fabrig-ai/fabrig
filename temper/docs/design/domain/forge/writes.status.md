# writes: status

2026-11-29. Where the tree's code lags or departs from [writes.md](writes.md).

- **Not yet:** 4: a pull's base commit is judged as a read of its base
  branch (`temper-engine-domain-forge/src/domain/writes.rs`,
  `observe_pull_state`), so a change's step waits and holds on one GitHub
  left where the pull's head was last pushed (`domain/change_reads.rs`,
  `pull_commits`) [in flight: change 40549].
- **Not yet:** 5: a release reads its pull's base commit as before, so a
  change held on one holds again [in flight: change 40549].
