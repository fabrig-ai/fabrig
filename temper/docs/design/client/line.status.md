# line: status

2026-12-11. Where the tree's code lags or departs from [line.md](line.md).

- **Not yet:** 6: the terminal's kept-key index is bounded by
  `requests.requests`, but the native store's byte limit gives no such
  bound on the decoded record count. An excess distinct kept key fails
  an `expect` before jig can refuse the store; the process aborts without
  the store refusal.
