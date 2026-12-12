# changes: status

2026-12-12. Where temper's code lags or departs from [changes.md](changes.md).

- **Departs:** 5, *A read keeps its place*, and 6, 4: a walk's next forge read, asked ahead of the read line once its place is reclaimed, still enters the forge client as a fresh read under its keeping reserve, so a walk under way whose foreground share is spent while a keeping read is due ends busy (jig's `Why::Busy`), because that reserve keeps the forge's keeping-up from starving and a priority flag on fresh reads would be a second admission policy in skein.
