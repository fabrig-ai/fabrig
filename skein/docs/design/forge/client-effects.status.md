# client-effects: status

2026-11-23. Where the tree's code lags or departs from [client-effects.md](client-effects.md).

- **Not yet:** 1.4: an update is
  proved by a `Compare`'s empty commits (`outbox.rs`, `outbox/answer.rs`),
  not a `Range`.

- **Not yet:** 1.3: the update conformance gap remains `forgejo.status.md`, 2.
- **Not yet:** 1.4: an update's check compares its pull request's base
  commit, not its base branch's head read afresh
  (`outbox/answer.rs`, `pulled`) [in flight: change 40546].
