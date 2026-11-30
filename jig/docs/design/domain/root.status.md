# root: status

2026-11-30. Where jig's code lags or departs from [root.md](root.md).

- **Not yet:**
  3: nothing split in `ops`'s root, its connectors delivering a
  settlement and its news apart. [in flight: change 25890]
  3: nothing split in the test root, the test connector delivering a
  fact and its drift apart. [in flight: change 25892]
  3: each root choosing its owed decision and parking by `engine::idle`,
  reading neither the core's finishing nor its fleet's readiness.
  [in flight: change 25894]
  3, 10: each input's one class read from the engine's `class`; a public
  read admitted under the public watermark alone, no root counting
  public reads in flight. [in flight: change 25898]
- **Departs:** 3, 5, 11: the test root is not in `ops`'s shape: its
  `Domain` keeps `now`, `store_answers` and `busy` beside
  the journal between steps, its `release` steps released callbacks
  before draining `now`, its restart puts loads in `now`, and its held
  fleet events run otherwise than `ops`'s. Aligning them moves when an event
  runs, and what it keeps is the user's to decide, and they deferred it on
  2026-11-06 (section 14; the code's side is
  `jig/docs/development/debt/D004-ops-root-jig-wiring.md`).
  11, 12: `ops`'s root passes a triage's delegate batch through
  `jig-ops-protocol-observability` in the step, rather than handing it
  out, because a hand-out would commit the connector's rows and the
  procedure step apart (the code's side is
  `jig/docs/development/debt/D004-ops-root-jig-wiring.md`).
  3: the user's request of 2026-11-05 has temper's consumers use `Class`,
  but `temper-engine-domain-boundary/src/admission.rs`, `completes`, keeps
  its yes or no, as the section allows, reading `LinkUp`'s `new_work` and
  the hosts' port's class, because `Class` would change the public
  `completes`, whose callers read a `bool`.
