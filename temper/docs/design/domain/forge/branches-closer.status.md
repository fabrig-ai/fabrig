# branches-closer: status

2026-12-07. Where the tree's code lags or departs from [branches-closer.md](branches-closer.md).

- **Not yet:** 1, *The goal's acceptance of its routed findings*: the closer checks no routed finding before its land step or its report [in flight: change 38266].
- **Not yet:** 1, *The goal's acceptance of its routed findings*: the land step's change merges at any head [in flight: change 38285].



- **Not yet:** 1, *Room and admission*: the relay's message room is
  `tasks.batch`. With a batch of one, both relays require two places to
  send a held answer and its delivery notice together. The change keeps
  making another step due without delivering either; the closer waits.

- **Design departs:** 1: *A close found outdated*, *Kept*: the request of 2026-11-27 asks for the catch-up once per goal tip; the closer asks it once per close request, since its own catch-up moves the goal's branch's tip, so a rule by tip would catch up again after it. The intent, one catch-up for the goal's work and none in a loop, is kept. Decided by the goal's designer, 2026-11-27.

