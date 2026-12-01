# bounded-waits: status

2026-12-01. Where the design lags or departs from [bounded-waits.md](bounded-waits.md), once its milestone's seven goals and the five that followed them have landed (`bounded-waits.execution.md`, 1 and 3).

- **Design lags:**
  - 3.2: a follow's and an after-landing tier's steps report no `step` wait of their own: their idle time is jig's `news` (`../domain/forge/waits.md`, 2 and 11).
  - 4.1: a red change waiting for its repair's verdict, a ready change whose train jig refused, and an answer a relay holds for message room report no deadline (`../domain/forge/waits.md`, 4, 6 and 11), though 4.1 bounds every wait it doesn't name: a retry, or a step due at once, is a wake, not a bound.
  - 4.2 and 8: the sign-off card under Needs you shows its age but no overdue mark, and its row carries no bound to derive one from (`../client/forge/README.md`, 4.1; `../client/forge/records.md`, 12), though the sign-off's wait goes overdue (`../domain/forge/waits.md`, 4).
  - 7: some full tables still refuse with a bare value naming neither the table nor its figure: a sign-in's exchanges and mints, busy (jig's `protocol/client/README.md`, 10); pending keys and creation flights, `Again(Busy)` (jig's `domain/people/acts.md`, 1); key sources and pending adoptions, `NotStored` (jig's `protocol/llm.md`, 5.1); a forge past `forge.forges`, busy (`../protocol/forge/engine.md`, 2); an agent's forge call on a full outbox, `Unavailable` (`../domain/forge/room.md`, 5).
- **Design departs:**
  - 3.2: a wait for the owners' sign-off of `.temper/` names that sign-off and the owner role, not a rule, since it is none (`../domain/forge/temper-dir.md`, 5); under the turn its *since* is the change's stall's origin at gating, where it waits before it is ready (`../domain/forge/waits.md`, 3 and 4). The goal's design, 2026-12-01.
  - 4.1 and 4.3: a wait behind a recorded forge outage has no bound while the outage lasts, its reason `behind an outage`, and takes its own bound back at the outage's end, moved later by the gap (jig's `domain/engine/waits.md`, 5; `../domain/forge/waits.md`, 2): an open gap gives no instant to show. The forge-outage goal's design, 2026-11-29.
  - 4.3: a forge outage moves no task's deadline, which only its worker's suspension moves: a task with a deadline whose wait is behind an outage is still held at that deadline (`../domain/forge/waits.md`, 2). Decided by the drafter, 2026-11-29.
  - 5.1: a held answer is no edge the stuck walk reads, since it is an application's procedure's own state, not one of jig's edges; a circle through one ends at its asker's `question` bound or its watcher's `news` bound (jig's `domain/tasks/stuck.md`, 7, and its open question). The stuck goal's design, 2026-11-25.
  - 12: a record past its bound is no finding while its component withholds the timers that take outcomes, settling or stopping, though it has become none of the four: the next start decides it afresh (jig's `domain/testing-fakes.md`, 1.1; `domain/engine/restart.md`). The tests goal's design, 2026-11-29.
- **Open:** none. The stock figures are the user's of 2026-11-24 (`bounded-waits.md`, 4.1).
