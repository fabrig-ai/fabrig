# following: status

2026-12-01. Where temper's code lags or departs from [following.md](following.md).

- **Not yet:** 3, *Every line read*: each event keeps its line in the chat's timeline, but its next run reads only the newest pending line of its work's news, by jig's news merge [in flight: change 28362].
- **Design departs:** 4: a question is judged once while its row is kept. Once `../forge/attention.md`, 5's limit erases that row, after 7 days, or past its day when the project is at `forge.decided_per_project`, the question may be judged again: the row is the only record of the judgement.
- **Design departs:** 7, *A work's state*: a root whose ending no task or forge row still holds reads `ended` rather than `landed`, `failed` or `cancelled`. A question, hold or proposal of a descendant whose ancestry is no longer live counts toward `asks you` only when its asker is the offer's root. The read joins live rows and loads no archived ancestry.
- **Not yet:** 7, *Marked as its work moves*: a change in a work's state alone delivers no `Copy` watch, so a watcher sees the new state at its next read or at the copy record's next change; a chat whose close has begun keeps its offers in its person's `offers` until it ends [in flight: change 28360].
- **Not yet:** 7, *Needs you through `temper ctl inbox`*: `inbox` prints no suggestion and no standing offer [in flight: change 28364].
- **Not yet:** 7, *Decided for you through `temper ctl decided`*: `temper ctl` has no `decided list` and no `decided overturn` [in flight: change 28365].
