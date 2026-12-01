# hint-backstop: status

2026-12-01. Where the design lags or departs from [hint-backstop.md](hint-backstop.md).

- **Design lags:**
  - 3 and 4: `jig/docs/design/domain/tasks/messages.md`, 2, merges news per subscription as a hint to read afresh, with `each` for events; it names no subject, no item kind and no merged slot's line.
  - 5: `jig/docs/design/domain/tasks/deferrals.md`, 2, keeps the seen fact for questions alone, and jig sends a connector no `Taken`.
  - 6 and 7: `temper/docs/design/domain/areas.md`, 5, sends findings news one entry a finding while the inbox has room, past it the merged slot (change 28882), with no settle and no backstop; `temper/docs/design/domain/findings.md`, 6, keeps no per-holder sent or taken record.
  - 8: `temper/docs/design/domain/findings.md` and the ctl reads print no item state.
  - 9: `temper/docs/design/domain/forge/topics.md`, 1.1, names no subject per topic, and a goal's landing steps share subscription 0.
- **Design departs:** none.
- **Open:** 12's three questions: a reminder for a taken item left unsettled (the draft's default: none), the backstop's pace for a goal a finding is routed to, and a person's inbox as an owner of items.
