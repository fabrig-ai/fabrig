# deferred-questions: status

2026-11-30. Where the design lags or departs from [deferred-questions.md](deferred-questions.md).

- **Design lags:** all of it, since no goal has started (`deferred-questions.execution.md`, 1). The design documents still say otherwise:
  - 3, 5 and 6: an open question left by a run that parks idle wakes the task again, at every park (`jig/docs/design/domain/tasks/messages.md`, 2), and a park that wakes at once waits a pause first (the same, 3).
  - 4: `message` has three forms (`jig/docs/design/domain/engine/executors-tools.md`, 1).
  - 5: the stuck walk has no deferral edge (`jig/docs/design/domain/tasks/stuck.md`, 4).
  - 8: no wait names a deferral (`jig/docs/design/domain/engine/waits.md`, 2).
- **Design departs:** none.
- **Open:** none.
