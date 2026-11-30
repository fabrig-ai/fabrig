# branches-closer: status

2026-11-30. Where the tree's code lags or departs from [branches-closer.md](branches-closer.md).

- **Not yet:** 1, *Room and admission*: the relay's message room is
  `tasks.batch`. With a batch of one, both relays require two places to
  send a held answer and its delivery notice together. The change keeps
  making another step due without delivering either; the closer waits.
- **Not yet:** 1, *Its authority across attempts*, *Executors*: a step's change takes the closer's delegation as stored, so a closer holding an executor since narrowed out of the rules or the project's policy is refused its steps (`temper-engine-domain/src/route/forge_route/closer_route.rs`, `delegate`) [in flight: change 27734]

- **Design departs:** 1: *A close found outdated*, *Kept*: the request of 2026-11-27 asks for the catch-up once per goal tip; the closer asks it once per close request, since its own catch-up moves the goal's branch's tip, so a rule by tip would catch up again after it. The intent, one catch-up for the goal's work and none in a loop, is kept. Decided by the goal's designer, 2026-11-27.

