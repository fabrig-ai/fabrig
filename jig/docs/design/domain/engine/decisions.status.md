# decisions: status

2026-11-27. Where the tree's code lags or departs from [decisions.md](decisions.md).


- **Not yet:** 1.1: the whole project-deletion commit has no
  established admission price against `journal.writes`, because the
  established allowance covers settings-proposal withdrawals alone,
  excluding the remaining state writes, closing the project and cancellation
  operations. No reason is recorded.
- **Not yet:** 1.3: a retained task's watch, when its construction loads
  the task, takes a read past `load_slots` while the lane has room, so it
  can take the two reads erasure's walks keep, and an erasure walk then
  finds no room [in flight: change 28549].
