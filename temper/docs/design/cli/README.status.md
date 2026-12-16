# README: status

2026-12-16. Where temper's code lags or departs from [README.md](README.md).

- **Not yet:** 7.2 and 8: `temper-worker-shell` still declares and reads `TEMPER_INTERNAL_WORKSPACE_REUSE`, and the box's table holds it. [in flight: change 41710]
- **Not yet:** 10: `temper-box`'s suite still launches the binary for
  each row of its table (`temper/bin/temper-box/tests/suite/table.rs`),
  rather than its crate's unit tests holding the rows beyond one launch
  per path.
