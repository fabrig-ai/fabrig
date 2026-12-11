# line: status

2026-11-29. Where the tree's code lags or departs from [line.md](line.md).

- **Not yet:** 1, 7: the full sign-ins' line says the earliest ends at T, where the design has it now expire at T unless it is used [in flight: change 39877].

- **Not yet:** 6: the terminal's kept-key index is bounded by
  `requests.requests`, but the native store's byte limit gives no such
  bound on the decoded record count. An excess distinct kept key fails
  an `expect` before jig can refuse the store; the process aborts without
  the store refusal.
