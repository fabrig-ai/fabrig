# hint-backstop: status

2026-12-01. Where the design lags or departs from [hint-backstop.md](hint-backstop.md).

- **Design lags:**
  - 3 to 5: `jig/docs/design/domain/tasks/deferrals.md`, 2 to 4, keeps the seen fact, the deferral and their holdings for questions alone; no design names a holding with an owner, subject and generation, a receipt to the owner, or a settled, deferred or owed state.
  - 6: `jig/docs/design/domain/tasks/messages.md`, 2, shows open questions in a run's waiting section and merges news per subscription as a hint, with `each` for events; no brief section lists other holdings.
  - 7: `jig/docs/design/domain/tasks/stuck.md`, 5, reminds a seen question once, by the stuck walk, and no other work.
  - 8: no owner keeps a backstop; pacing scans the inbox alone (`jig/docs/design/domain/tasks/messages.md`, 3).
  - 10: `temper/docs/design/domain/areas.md`, 5, sends findings news one entry a finding while the inbox has room (change 28882) and keeps no delivery state; `temper/docs/design/domain/findings.md`, 6, has no `defer`; the tiers' direct reds, a copy's repair approvals and failed saves keep none either.
- **Design departs:** none.
- **Open:** 14's three questions: the reminder's pace after the first (the draft's default: daily), a deferral's longest span, and whether a red sent straight to a goal is a holding of its own.
