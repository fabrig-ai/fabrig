# holds: status

2026-12-12. Where the tree's code lags or departs from [holds.md](holds.md).

- **Not yet:** 2: the core's resource-role map (`tasks.resource_reports`)
  drops a new entry past its room without answering the connector, and
  sets a sticky full flag so unknown entries fail closed.
- **Not yet:** 2: the tasks child's resource-access map (`tasks.resource_reports`)
  likewise drops a new entry past its room without answering the connector,
  and sets a sticky full flag so unknown entries fail closed.
- **Not yet:** 3: a claim naming a write its task may not take is paused and claimed again with no bound, instead of holding its task with words naming the resource and its holder [in flight: change 40326].
- **Not yet:** 6: a live report of a new pool past `tasks.pools` fails an
  assertion instead of answering its connector; restore refuses with the bound.
