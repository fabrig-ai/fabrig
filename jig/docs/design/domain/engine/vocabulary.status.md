# vocabulary: status

2026-11-30. Where the tree's code lags or departs from [vocabulary.md](vocabulary.md).

- **Not yet:** 2.3: temper's forge routes reading nothing of the core. [in flight: change 27208]
- **Not yet:** 2.3: temper's forge route file and its root's forge parts reading nothing of the core. [in flight: change 27209]
- **Not yet:** 2.3: temper's host route, tools and worker link reading nothing of the core. [in flight: change 27210]
- **Not yet:** 2.3: temper's tools, work recipes and application requests reading nothing of the core. [in flight: change 27214]
- **Not yet:** 2.3: temper's pages reading nothing of the core. [in flight: change 27218]
- **Not yet:** 2.3: temper's settings judgement reading nothing of the core. [in flight: change 27219]
- **Not yet:** 2.3: temper's service and shell reading nothing of the core. [in flight: change 27220]
- **Not yet:** 2.3: no temper code calling `Engine::core`. [in flight: change 27221]
- **Not yet:** 2.3: `Engine::core` gone. [in flight: change 27222]
- **Not yet:** 2.3: temper's Home status census, a leaver's standing roles, the copy sweep's idle holders and trials' rows still read the core through `Engine::core` (`peers.md`, 9).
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
  the core, `test_access`'s `core_mut` and `step_core`, behind the
  test-only gate `test-access`, where the draft's 4.5 has worlds read
  and set up the engine as its peers do. Why: about 350 set-ups, and
  the fleet's host commands the tests drive, have no port yet, and
  moving them onto the ports and seeded stored records is a later pass
  (3), outside the milestone. No production crate enables the gate.
  Decided by goal 19175's requester, 2026-11-30.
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
