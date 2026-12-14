# vocabulary: status

2026-12-14. Where the tree's code lags or departs from [vocabulary.md](vocabulary.md).

- **Not yet:** 2.3: the application's read of the questions open for a task to answer, each its number and asker (`jig-domain-core-vocabulary`, `engine/application.rs`, `Read`).


- **Not yet:** 2.6: `settings::Up::Defaults` carries no connector's own changes.

- **Design departs:** 2.2: `Request` has `AskApplication` and
  `AskDecided` beside the draft's four marks
  (`temper/docs/design/draft/jig-domain-api.md`, 4.2 and 4.3). Why: an
  application's judgement of a party's role or settings act is its own
  rule, which no connector owns and the contract's `Ask` can't address,
  and a decided call's part is the engine's record, which the contract
  can't name. Built during the milestone with no design of its own;
  designed by goal 19181's designer, 2026-12-01.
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
- **Design departs:** 2.3, *No root reads the core*: an application
  reads some facts of the core in-process, a task's context among them,
  and a recipe's bytes parameter by project, work root, recipe name and
  number (`../tasks/recipes.md`, 8), which temper's root reads for a
  row's running word as it makes the row's parts. Why: a running word is
  a recipe's, and the work's recipes move (`../tasks/recipes.md`, 5);
  carrying them in every parts ask would copy up to 8 templates per row,
  where the read takes the one parameter afresh. Decided by goal 40041's
  designer, 2026-12-12. It reads too the questions open for a task to
  answer, each its number and its asker, as `answers` and `message`'s
  answer form take them, which temper's root reads as it plans a copy
  chat's brief (`temper/docs/design/domain/copies/following.md`, 4).
  Why: the list names each question's asker's classes, and only the few
  chats answering a question read it, where carrying the questions in
  every task's context would gather them for every task. Decided by
  goal 40860's designer, 2026-12-14.
