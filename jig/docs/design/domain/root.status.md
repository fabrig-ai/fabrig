# root: status

2026-12-01. Where jig's code lags or departs from [root.md](root.md).

- **Not yet:**
  3, 6, 12: `ops`'s connectors classing their own events and giving
  their own declarations, so `ops`'s root keeps no connector's classes
  and no table of its kinds. [in flight: change 30060]
  2, 3, 7, 12: `ops`'s root in the one shape: its events the engine's
  input whole, one variant per connector and the application's own
  entrances; one arm per mark of the engine's and one function per
  connector; one `assemble(root, peer)`; release by peer; its tree with
  no `link.rs` and no `client_documents.rs`. [in flight: change 30061]
- **Departs:** 3: the user's request of 2026-11-05 has temper's consumers use `Class`,
  but `temper-engine-domain-boundary/src/admission.rs`, `completes`, keeps
  its yes or no, as the section allows, reading `LinkUp`'s `new_work` and
  the hosts' port's class, because `Class` would change the public
  `completes`, whose callers read a `bool`.
