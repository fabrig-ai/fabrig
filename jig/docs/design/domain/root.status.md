# root: status

2026-11-30. Where jig's code lags or departs from [root.md](root.md).

- **Not yet:**
  3: `ops`'s root and the test root ending each decision by `finish`
  and `seal`, making the owed one by `advance`, reclaiming by
  `reclaim`, and knowing their stopping, settling, start refusal and
  clocks themselves. [in flight: change 26201]
  3: temper's root the same. [in flight: change 26203]
  3: every root making the owed decision by firing `Timer::Advance`.
  [in flight: change 26264]
  3: jig's roots calling no method of the core's. [in flight: change 26258]
  3: the roots taking no effect owner of the core. [in flight: change 26257]
  3: temper's root taking no news number, message number, token or
  person-answers switch of the core. [in flight: change 26259]
  3: temper's root deciding and reserving no named call, and numbering
  no adopted party, in the core. [in flight: change 26260]
  3: temper's root taking no subscription number of the core.
  [in flight: change 26261]
  3: temper's root taking no entry number or candidate of the core.
  [in flight: change 26262]
  3: temper's root taking no task seed of the core. [in flight: change 26263]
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
