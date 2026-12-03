# holds: status

2026-12-03. Where the tree's code lags or departs from [holds.md](holds.md).

- **Not yet:** 2: a connector's ordinary batch is refused for a missing
  report before it can wait whole without reserving funding [in flight: change 32589].
- **Not yet:** 2: the core's resource-role map (`tasks.resource_reports`)
  drops a new entry past its room without answering the connector, and
  sets a sticky full flag so unknown entries fail closed.
- **Not yet:** 2: the tasks child's resource-access map (`tasks.resource_reports`)
  likewise drops a new entry past its room without answering the connector,
  and sets a sticky full flag so unknown entries fail closed.
- **Not yet:** 6: a live report of a new pool past `tasks.pools` fails an
  assertion instead of answering its connector; restore refuses with the bound.
