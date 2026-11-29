# README: status

2026-11-29. Where temper's code lags or departs from [README.md](README.md).

- **Not yet:** 9 and 11.1: the reference documents and `test-env` are beside this page, with a common environment page, and `temper-box-shell`'s tests check the deployment binaries' environment documents from all five tables [in flight: change 24569].
- **Not yet:** 10: `temper-box`'s suite still launches the binary for
  each row of its table (`temper/bin/temper-box/tests/suite/table.rs`),
  rather than its crate's unit tests holding the rows beyond one launch
  per path.
