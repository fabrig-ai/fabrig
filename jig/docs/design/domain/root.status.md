# root: status

2026-11-29. Where jig's code lags or departs from [root.md](root.md).

- **Not yet:** 5: a run's call is fenced, then handed out to be decoded, and no staged call is kept under a token. [in flight: change 23897]
- **Not yet:** 5: a fenced run's answer is handed to the root, read with its parts and given back. [in flight: change 23907]
- **Not yet:** 5: a recorded call's rendered bytes come back as `Event::SettledCall`. [in flight: change 23908]
- **Not yet:** 5: an ask's answer comes back as a fleet event the root builds. [in flight: change 23909]

- **Departs:** 3, 5, 11: the test root is not in `ops`'s shape: its
  `Domain` keeps `now`, `store_answers`, `busy` and `public_reads` beside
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
  but `temper-engine-domain/src/admission.rs`, `completes`, keeps its yes
  or no, as the section allows, reading `LinkUp`'s `new_work`, because
  `Class` would be a new dependency and would change the public
  `completes`, whose callers read a `bool`.
