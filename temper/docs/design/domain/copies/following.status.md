# following: status

2026-12-01. Where temper's code lags or departs from [following.md](following.md).

- **Design departs:** 4: a question is judged once while its row is kept. Once `../forge/attention.md`, 5's limit erases that row, after 7 days, or past its day when the project is at `forge.decided_per_project`, the question may be judged again: the row is the only record of the judgement.
- **Design departs:** 7, *A work's state*: a root whose ending no task or forge row still holds reads `ended` rather than `landed`, `failed` or `cancelled`. A question, hold or proposal of a descendant whose ancestry is no longer live counts toward `asks you` only when its asker is the offer's root. The read joins live rows and loads no archived ancestry.
- **Not yet:** 3, *Every line heard*: each line of a chat's work a quiet holding, `work line K`, settled as it is heard (`holdings.md`) [in flight: change 29853].
