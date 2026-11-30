# triager-acts: status

2026-11-30. Where the design lags or departs from [triager-acts.md](triager-acts.md).

- **Design lags:**
  - 1, 4.1: [../domain/red-repairs.md](../domain/red-repairs.md), sections 1, 2 and 4.2: the triager calls `decided` before `repair`, and `repair` judges no class, writes no Decided-for-you row and takes no `answered`.
  - 3: [../domain/red-findings.md](../domain/red-findings.md), section 4: a red finding's read holds no `Repair:`, `Attempts:`, `Repair goals live:` or `Funds:` line.
  - 4.1, 8: [../domain/forge/attention.md](../domain/forge/attention.md), section 6: a classes item has no `act`, and the stock's routine-repair item is found by its number, 8, through `decided`'s `under`; section 5: no act writes a row of its own, and a row names no goal.
  - 4.2: [../domain/areas.md](../domain/areas.md), sections 6 and 7: no act `escalate`; the triager asks a group with a person task it builds, as `need ask` makes one ([../client/ctl/tools-acts.md](../client/ctl/tools-acts.md), section 1). [../client/ctl/findings.md](../client/ctl/findings.md): no `finding escalate`, no `finding repair --answered`.
  - 6: [../domain/red-repairs.md](../domain/red-repairs.md), section 6: a goal started on a person's answer is made with `goal` and `route`, not `repair`.
  - 7: [../domain/red-repairs.md](../domain/red-repairs.md), section 9: charter 14's words say the `decided` step and the hand-built person task.
- **Design departs:** none.
- **Open:** none.
