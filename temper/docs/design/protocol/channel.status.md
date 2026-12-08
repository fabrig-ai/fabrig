# channel: status

2026-12-08. Where temper's code lags or departs from [channel.md](channel.md).

- **Not yet:** 2, 4 and 7: carry the assembled mode in `Items` on both the socket and box paths. A confined assignment without a workspace needs mode-only items; the worker must retain the mode without preparing or saving a workspace. An unconfined assignment without workspace content still needs no items, and jobs do not use the field. [in flight: change 39463]

- **Not yet:** 8: jig's ceiling for `saved` is 65,536, below what temper's payload ceilings let the checkout's conflicts make, so a raise of `checkout.conflicts` past about 120 meets it before the links' rooms.

- **Not yet:** 8: a Forgejo connected as its admin is not refused at its connect when its remote could pass the checkout's `name_bytes`: the start holds the machine's places alone to it (`temper-service/src/startup/checks.rs`, `machine_remote`), and a longer remote fails its item's encoding at an assignment (`temper-service/src/translate.rs`, `repository_item`).
- **Departs:** 8: a lent credential's bound, keys included, is `accounts.token` alone on the engine and the worker, checked against smith's credential and program-name bodies only (`temper-service/src/worker_settings.rs`, `startup/checks.rs`), because jig's key bound is that token bound capped by the client wire's keyed value (jig's `jig-protocol-config/src/core.rs`).

