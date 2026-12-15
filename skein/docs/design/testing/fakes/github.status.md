# github: status

2026-12-15. Where the tree's code lags or departs from [github.md](github.md).



- **Not yet:** 1.3: a pull's head moved is logged `pull_request` `opened`, and a job's end `workflow_job` alone, with no `check_run` or `check_suite`; 1.4: an update is always made at its answer (`skein-fake-forge-github/src/delivery.rs`) [in flight: change 40917].
- **Not yet:** 1.1: an issue's comments ignore `since`, on the Forgejo
  layer (`skein-forge/src/forgejo/server/items.rs`) and the GitHub layer.
 
- **Not yet:**  the refused-copy repository and delete-scope gaps remain `forgejo.status.md`, 1.  The path-read refusal gap remains `forgejo.status.md`, 1.  The private-source fact remains `forgejo.status.md`, 1. 1.2: the GitHub layer refuses no push as `GH013`: a push reaches the domain, whose `Rejected` is its only refusal. So 11's required-signatures fact stays unchecked on the fake.
- **Departs:**  the shared-type departure remains `forgejo.status.md`, 1.  The captured-request queue departure remains `forgejo.status.md`, 1. 1.6: the user's request of 2026-11-04 has the fixture's App, accounts and repositories built once, in the fake; that holds in skein alone. Four builders of temper's stand beside it, each starting `Peer::github` from its own `Config` (`temper/crates/temper-fake/src/forge/github.rs`, `temper/tests/client-browser/src/github.rs`, `temper/tests/one-process/src/lower/github.rs`, `temper/tests/real-loop/src/github.rs`), because the item that request paid is skein's and they write no HTTP of their own. 3: `skein/docs/foundation/programming-model.md`, 5.4 asks that a state hold exactly its data, with no lifecycle in `Option`s beside it, but `skein-fake-forge-http/src/connection.rs`'s `Connection` keeps the captured head, the reply in hand and its offset beside a data-less `State`, as `github.md`, section 3 has it, because the core took the shape both servers had, so that no behaviour moved; no debt item names it.
