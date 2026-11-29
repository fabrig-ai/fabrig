# vocabulary: status

2026-11-29. Where the tree's code lags or departs from [vocabulary.md](vocabulary.md).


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
- **Design departs:** 2.4: the user asked, on 2026-11-27, that no root
  receive or name `core::Held::Store`. None receives one, but
  `core::Held` keeps the case, so a root's match over it, which lists
  every case, still names it, in an arm that routes nothing. Why: the
  core's steps queue each load among their other held requests in the
  one queue of requests they share, and a queue of the engine's outputs
  in its place reshapes every step of the core, which is the clean-up's
  (3, *The engine as the API*) and moves no behaviour this fix needs.
  Decided by the goal's designer.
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
  given back, `In::Hosting`, where the draft's 10 and 11 have the engine
  hold the host's assignment and the root put its parts together as it
  leaves. Why: the fleet's start needs the run's workstream, which only a
  workspace's connector knows (temper's forge) and the contract's
  workspace plan does not carry; the move waits for the plan to name it
  (3). Decided by the goal's designer, 2026-11-29.
- **Design departs:** 2.7: what a root gives back crosses as
  `In::Hosting` (a claimed run put together, a call's answer, a recorded
  call's rendered bytes, an ask's answer), which the draft's 4.2 does not
  have. Why: none comes from a link, and each finishes work the hosts'
  port admitted. Decided by goal 19169's designer, 2026-11-29.
- **Not yet:** 2.7: a fenced run's answer is handed to the root and read
  back with the application's parts (`Peer::Host`'s and `In::Host`'s
  `Answer`, `host::In::Receipted`, `Down::Dropped`). [in flight: change 23907]
- **Not yet:** 1.2, 1.4 and 2.7: a run's call is fenced, then handed out
  to be decoded (`Now::Call`); the engine keeps its route by the call's
  name. [in flight: change 23897]
- **Not yet:** 2.7: the engine keeps turns, parts and messages under
  tokens in its hosts' module's table. [in flight: change 23898]
- **Not yet:** 2.7: a recorded call's rendered bytes come back as
  `Event::SettledCall`, not by `In::Hosting`. [in flight: change 23908]
- **Not yet:** 2.7: an application's ask's answer comes back as a fleet
  event its root builds, not by `In::Hosting`. [in flight: change 23909]
