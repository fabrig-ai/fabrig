# finding-holdings: status

2026-12-01. Where temper's code lags or departs from [finding-holdings.md](finding-holdings.md).

- **Departs:** 6: a `defer` until a task's end that jig refuses for its watch, or for want of room, is answered `Refused: until task T: ` and general words, not the watch's own refusal as `subscribe` answers it, since jig's `defer_refused` doesn't carry it (`jig/docs/design/domain/tasks/holdings.status.md`).
- **Not yet:** 6, *Or by its holder's `message`*: a finding deferred by its holder's `message`, kept on its record from jig's unasked `deferred` [in flight: change 29853].
