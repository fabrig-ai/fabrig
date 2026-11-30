# connectors-procedures: status

2026-11-30. Where the tree's code lags or departs from [connectors-procedures.md](connectors-procedures.md).


- **Not yet:** 1.2: a procedure waiting for `tasks.tasks` or `tasks.project_tasks`
  keeps a durable room condition and its refusal order, but has no time
  bound and no `room` record in the task's waits.
- **Not yet:** 1.3: every effect of a step within its one decision.
  1.7: a procedure told to drain.
- **Not yet:** 1.1, *What it takes*, and 1.3, a step told where its passed messages went: no connector declares what a procedure takes [in flight: change 27366].
