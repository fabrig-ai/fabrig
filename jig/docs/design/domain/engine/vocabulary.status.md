# vocabulary: status

2026-11-30. Where the tree's code lags or departs from [vocabulary.md](vocabulary.md).

- **Not yet:**
  2.1: `finish`, `seal`, `advance` and `reclaim`; `ops`'s root and the
  test root ending their decisions, making the owed decision and
  reclaiming by them. [in flight: change 26201]
  2.1: temper's root on the same functions, its header reaching the
  journal as `seal`'s write. [in flight: change 26203]
  2.1: the owed decision as the engine's `Timer::Advance` through `due`
  and `fire`, `advance` gone. [in flight: change 26264]
  2.3: `ops`'s root and the test root reading nothing of the core: a
  connector's read admitted, a stale attempt dropped and a charter's
  room judged without it. [in flight: change 26258]
  2.3, 2.6: the core world and its kits giving the engine its ports'
  inputs alone, the start from the store's open. [in flight: change 26211]
  2.3, 2.6: jig's other kits and worlds, and `ops`'s root's tests, the
  same. [in flight: change 26212]
  2.3, 2.6: temper's tests the same. [in flight: change 26213]
  2.2, 2.3: the core's routes making the engine's outputs themselves,
  host work translated at its place once the outputs are final; the
  core's own `Request`, `Ask`, `Held` and `Now` gone, its own event,
  step, fire and entrances private, and `Engine::core_mut` gone.
  [in flight: change 26217]
  2.1, 2.2: `In` and `Out` named `Event` and `Request`, the core's
  crate root re-exporting the engine's functions and enums.
  [in flight: change 26219]
- **Design departs:** 2.1: the engine has `finish`, `seal` and
  `reclaim` beside the draft's five functions
  (`temper/docs/design/draft/jig-domain-api.md`, 4.1 and 4.5). Why: a
  root's decision steps the engine more than once, so only the root
  knows when its hand-offs are done; the deployment's header counts
  every commit, the root's and its connectors' writes among them, so
  `seal` comes after the last `finish`'s outputs are routed and the two
  can't be one; and skein's step machines free what retired at the
  iteration's reclaim point (`skein/docs/foundation/programming-model.md`,
  2). What the engine owes while it is not idle is its timer
  `Timer::Advance`, not a function. Decided by goal 19175's designer and
  narrowed by its requester's answer, 2026-11-30.
- **Design departs:** 2.3: kits and worlds keep an exclusive access to
  the core, `test_access`'s `core_mut` and `step_core`, where the
  draft's 4.5 has worlds read and set up the engine as its peers do.
  Why: about 350 set-ups, and the fleet's host commands the tests
  drive, have no port yet, and moving them onto the ports and seeded
  stored records is a later pass (3), outside the milestone. Decided by
  goal 19175's requester, 2026-11-30. The module is compiled in every
  build, hidden from the documentation, and the repository step
  refuses a production source that names it
  (`jig/docs/design/domain/testing.md`, 4), by the user's approval of
  2026-12-01.
- **Design departs:** 2.3: temper's forge and pages still read jig's
  state through `Engine::core`, shared and read-only, where the draft's
  4.5 removes the access. Why: those reads go when the children become
  private (the execution file's J18). Decided by goal 19175's
  requester, 2026-11-30.
- **Departs:**
  1.2: the optional-answer facts departure remains `jig/docs/design/client/domain/contract/answers.status.md`, 1.
  1: the root interface has no text for public `Core::effect_owner` and
  `application_part_request`
  (`jig-domain-core/src/routing/flight.rs`) or `call_room`
  (`jig-domain-core/src/runs/calls.rs`), which the test
  service uses; no reason is recorded.
  1.1: children's timers arrive through `fire`, but the section has no
  text on how many due children a pass fires.
  `jig-domain-core/src/routing/timers.rs`, `due`, returns one `Timer`, the
  first due child in people, tasks, fleet, brief and accounts order;
  `temper-engine-domain/src/domain.rs`, `fire_routed`, fires it once per
  pass, and `jig-test-service/src/engine.rs`, `fire`, also fires one;
  no reason is recorded.
- **Design departs:** 2.6: the application's port says where the start
  is, `application::Out::Start { phase }`, which the draft's list of the
  application's outputs (`temper/docs/design/draft/jig-domain-api.md`,
  5.5) doesn't name. Why: the root's admission holds what waits for the
  start (the draft's 5.1), its reports and its stops name the phase, and
  the engine has no query to ask (the draft's 4.1), so the engine says
  each phase as it begins and the opening as none. Decided by the goal's
  designer, 2026-11-28.
- **Design departs:** 2.7: the hosts' port carries the link's own values
  (`jig-domain-link`'s `LinkUp` and `LinkDown`) for all a host says but
  its calls, asks and answers, where the draft's 5.2 has a `host::In` and
  `host::Down` of the core's own vocabulary. Why: a hello, a turn, a part
  and a notice cross as the channel decodes them, and a type of the
  engine's own would copy the link's field for field, a second type
  adding no meaning; a call, an ask and an answer have their own, where
  decoding at the edge gives them one (`decoding.md`). Decided by goal
  19169's designer and narrowed by goal 19170's, 2026-11-29.
- **Design departs:** 2.7: a claimed run is put together at its claim and
  given back, `Event::Hosting`, where the draft's 10 and 11 have the engine
  hold the host's assignment and the root put its parts together as it
  leaves. Why: the fleet's start needs the run's workstream, which only a
  workspace's connector knows (temper's forge) and the contract's
  workspace plan does not carry; the move waits for the plan to name it
  (3). Decided by the goal's designer, 2026-11-29.
- **Design departs:** 2.7: what a root gives back crosses as
  `Event::Hosting` (a claimed run put together, a call's answer, a recorded
  call's rendered bytes, an ask's answer), which the draft's 4.2 does not
  have. Why: none comes from a link, and each finishes work the hosts'
  port admitted. Decided by goal 19169's designer, 2026-11-29.
