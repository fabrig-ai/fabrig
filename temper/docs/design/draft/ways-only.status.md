# ways-only: status

2026-12-05. Where the design lags or departs from [ways-only.md](ways-only.md).

- **Design lags:**
  - 6.4: `../client/pages/home-decisions.md`: Decided for you's repair goal keeps the page's words, not the way's.
- **Design departs:**
  - 5.1, 6.3 and 9: a chat starts by its own request on the clients' wire, `StartChat`, not through `StartWork` (`../domain/copies/README.md`, 6; `../client/ctl/ways.md`, 4), since a `StartWork` with no `command` can't say it starts a chat, and 3.1 and 8 keep the chat's own door; and a client of the build before is refused at its hello, as at every change of the clients' wire's layout (`../protocol/wires.md`, 9), so no engine reads its `command` to ignore it. The goal's designer, 2026-12-03.
  - 5.2: a standing role's `start` refuses `into`, its words telling the role to ask its person, who adds the task with `temper ctl work start --into` (`../domain/agent/tools-start.md`, 3; `../client/ctl/ways.md`, 1), since adding beneath a gathering's root is the person's own delegate, which no task makes and no proposal carries (`jig/docs/design/domain/tasks/proposals.md`, 5). Task 31919, the goal's requester, 2026-12-03.
  - 5.5: a repair refuses a way whose start is a gathering or a person (`../domain/red-repairs.md`, 4.2 and 4.3), where the draft starts the way named: jig admits a gathering only as a party's root, while a repair's work is the triager's delegate, and a person is asked by an escalation (`../domain/escalations.md`), so routing findings to either would judge nothing a repair landed. The goal's designer, 2026-12-03.
  - 9: kind 4's `repairs.goal` leaves the store's and the client wire's texts with no tombstone (`../domain/red-repairs.md`, 8), where the draft keeps one: a record takes none (`skein/docs/design/data/codec/README.md`, 3), and no layout dev.fabrig.ai runs holds kind 4's `repairs` (`temper/tests/codecs/deployed/`), so no plan toward one needs it. Kind 12's `producer` keeps its tombstone. The goal's designer, 2026-12-03.
  - 9: a design session's document, a jig note in the chat's own scope, is erased by temper's engine at each start until dev.fabrig.ai has run that build (`../domain/agent/agents.md`, 4; jig's `domain/engine/briefs.md`, 2.3), not by a store job: notes are jig's rows, and finding a session's scope needs its task's charter, which no job's key range holds. Task 31919, the goal's requester, 2026-12-03.
- **Open:** none.
