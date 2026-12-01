# decisions: status

2026-12-01. Where the tree's code lags or departs from [decisions.md](decisions.md).


- **Not yet:** 1.3: a read that needs a flight while the read lane holds `load_slots` reads is answered busy at once; no read waits for room in order, and watches and restore pages take room ahead of it [in flight: change 29959].
- **Not yet:** 1.1: the whole project-deletion commit has no
  established admission price against `journal.writes`, because the
  established allowance covers settings-proposal withdrawals alone,
  excluding the remaining state writes, closing the project and cancellation
  operations. No reason is recorded.
