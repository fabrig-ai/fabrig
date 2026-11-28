# preparation: status

2026-11-28. Where the tree's code lags or departs from [preparation.md](preparation.md).

- **Not yet:** 2: a task's activation is not the engine's timer: the core asks its root `Now::Activate` in the decision that makes a task due, each root answers `Event::Activate` with its readiness, and the roots take due tasks with `Core::take_due` and read `Core::due_ready`.
