# branches-closer: status

2026-11-28. Where the tree's code lags or departs from [branches-closer.md](branches-closer.md).

- **Design departs:** 1: *A close found outdated*, *Kept*: the request of 2026-11-27 asks for the catch-up once per goal tip; the closer asks it once per close request, since its own catch-up moves the goal's branch's tip, so a rule by tip would catch up again after it. The intent, one catch-up for the goal's work and none in a loop, is kept. Decided by the goal's designer, 2026-11-27.
- **Not yet:** 1: step 2 lands every goal on its held branch, with no prepared landing or plan line, makes the step for a goal whose only diff is its plan, and no landed prepared landing stands for the goal's tip [in flight: change 22952].
