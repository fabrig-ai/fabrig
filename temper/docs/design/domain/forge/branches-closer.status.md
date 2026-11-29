# branches-closer: status

2026-11-29. Where the tree's code lags or departs from [branches-closer.md](branches-closer.md).

- **Not yet:** 1, *Room and admission*: the relay's message room is
  `tasks.batch`. With a batch of one, both relays require two places to
  send a held answer and its delivery notice together. The change keeps
  making another step due without delivering either; the closer waits.
- **Not yet:** 1, *A goal landing into its parent's branch*: its base the branch its parent holds, throughout its close [in flight: change 24748]
- **Not yet:** 1, *A milestone's closer*: its words, its report and its relays [in flight: change 24760]

- **Design departs:** 1: *A close found outdated*, *Kept*: the request of 2026-11-27 asks for the catch-up once per goal tip; the closer asks it once per close request, since its own catch-up moves the goal's branch's tip, so a rule by tip would catch up again after it. The intent, one catch-up for the goal's work and none in a loop, is kept. Decided by the goal's designer, 2026-11-27.

