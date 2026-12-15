# client-effects: status

2026-12-15. Where the tree's code lags or departs from [client-effects.md](client-effects.md).

- **Not yet:** 1.5: an update not found is looked for again only at its
  deadline, on no hint and at no pace of its own (`outbox/retry.rs`,
  `not_found`) [in flight: change 40918].

- **Not yet:** 1.4: an update is
  proved by a `Compare`'s empty commits (`outbox.rs`, `outbox/answer.rs`),
  not a `Range`.

- **Not yet:** 1.3: the update conformance gap remains `forgejo.status.md`, 2.
