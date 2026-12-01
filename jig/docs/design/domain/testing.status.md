# testing: status

2026-12-01. Where jig's code lags or departs from [testing.md](testing.md).

- **Not yet:** 4: `jig_domain_core::test_access` compiled in every build with no cargo feature, its gate the repository step's rule, and the engine's `drain_facts` beside it. [in flight: change 28352]
- **Design departs:** 4: temper-engine-domain's `Domain::drain_facts`
  stays on the root, compiled in every build and hidden from the
  documentation, where the request of 2026-12-01 moves it into the
  crate's own tests: temper's engine-domain world (`walking.rs`,
  `roles.rs`, `escalation.rs`, `forge_routes/tests.rs`) and the
  service component's fixtures drain through it too. It reaches the
  children through the engine's `drain_facts`, so `domain.rs` names no
  `test_access`, as the request asks. Decided by the goal's designer,
  2026-12-01.

- **Design departs:** 4: the tests' access is exclusive, where
  `temper/docs/design/draft/jig-domain-api.md`, 4.5 has worlds read
  and set up the engine as its peers do. Why: about 350 set-ups and
  the fleet's host commands have no port yet; their move is a later
  pass (`engine/vocabulary.md`, 3). Decided by goal 19175's requester,
  2026-11-30.

Section 5's keyed durable-row evidence and exhaustive forked cuts are
present. Section 9's seven store sweeps run in fuzzy, sharing their
checks with the chosen focused cuts. Complete snapshots, startup and
cold readback remain the contract; section 10 holds further observation
and world-cost work.

- **Departs:** 9: the focused stray-cleanup story selects its first cut
  with `Change::Make`, not the first `Change::Remove` the design names
  (`jig/tests/store/tests/suite/generations.rs`,
  `strays_cut_at_their_first_and_last_removal_are_gone_at_the_next_start`).
  Its second cut is the last removal, and fuzzy retains every cut with the
  same recovery checks. No reason for the first cut's substitution is
  recorded; the named removal remains required.
- **Not yet:**
  5.1, 5.2: the kit plays jig's peers itself, its `Application` seven
  functions, and jig's test root's world runs on it.
  [in flight: change 27130]
  5.1, 5.2: `ops`'s inline and joint worlds run on the kit.
  [in flight: change 27134]
  5.1, 5.2: temper's world runs on the kit. [in flight: change 27135]
  5.2: one `Application`, one harness and one store trait; the old
  harness gone. [in flight: change 27138]
- **Departs:** 3: the brief and notes worlds do not check the heap at each
  iteration as section 2 requires. Their suite entry points install the
  counting allocator and their fuzzy exercises use seeds, but
  `jig/tests/brief/src/world.rs` and `jig/tests/notes/src/world.rs` step
  without the heap check. No reason is recorded.

- **Not yet:** 9: core-world stories that opt out of the restart
  oracle with a named finding (`broken()` in `jig/tests/core`), most for
  a claim the start settles (`engine/README.md`, 6, step 3) changing a task's `chip`, `acts`
  or run `settings`, which the projection keeps durable, others for a
  frame's `needs` with a person proposal left pending and
  `Deployment.messages` advancing on a retried deadline; the core
  world's `world` and `direct` drivers run no oracle.

- **Not yet:**
  4: the core world's crash sweeps hold their prefix once, forking at each
  cut, and a disk world opens its disk store alone. [in flight: change 6765]
  4: the core world's deletion, agents-tools, decision-read and named-people
  families fork after their shared prefix. [in flight: change 6766]
  5: the conformance world's every-commit, deletion and snapshot sweeps hold
  their prefix once, and `Store::fork` copies the durable image.
  [in flight: change 6769]
  9: the core world's standing cost per test (construction, the observation
  per commit, the referee's scans, the closing oracle) is repaired.
  [in flight: change 6767]
  9: the core world's fuzzy sessions and settings tests read their evidence
  and configuration once. [in flight: change 6768]
  9: the store world's file-operation sweeps hold their settled prefix once.
  [in flight: change 6774]
  9: a store open takes no plan for an identical, shallow layout and finds
  its registry rows by key. [in flight: change 6775]
  9: the channel world's standing cost per world is repaired.
  [in flight: change 6776]
  9: the client-protocol world's standing cost per test is repaired.
  [in flight: change 6777]
  9: the client world's cost per world is repaired. [in flight: change 6778]
  9: the ops world's repeated work is repaired. [in flight: change 6779]
  9: the core world's stories are placed in `domain`, its disk cuts in
  `simulated` and its step tests in `step`, with their moves.
  [in flight: change 6788]
  9: the conformance world's stories are placed in `domain` and its HTTP
  settings carriage in `protocol`, with their moves. [in flight: change 6789]
  9: the client-protocol world's step tests are placed in `step`.
  [in flight: change 6790]
  9: the client world's scripted stories are placed in `domain`.
  [in flight: change 6791]
  9: the ops world's domain stories are placed in `domain`.
  [in flight: change 6792]
  9: the store and channel worlds' step tests are placed in `step`.
  [in flight: change 6793]
- **Not yet:** 9: the client-protocol world's byte and protocol stories run
  in its binary placed `simulated`, not `protocol`: a move into jig's
  `protocol` layer while main holds it over its budget is a change's red
  (`tools/tiers/budgets.md`, 8), so they move once main's figure is within
  it.

- **Not yet:** 9: the focused suite's CPU budgets are by layer (`tools/tiers/budgets.toml`),
  the CI builder's gate figures of 11-16 plus a tenth, by the user's word
  of 11-16, against an ideal of 30 s (`tools/tiers/budgets.md`, 6). The
  `jig-world-cost` and `jig-world-cost-2` requests leave further cost repairs;
  their whole-suite effect, and fuzzy's fit with the moved core and store
  sweeps and `Standard` drive, await the queue's after-landing record. The
  per-test shares in the latter request do not establish a saving or a
  whole-suite total. No budget or build setting changes are part of those
  repairs.
