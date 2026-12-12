# changes: status

2026-12-12. Where temper's code lags or departs from [changes.md](changes.md).

- **Not yet:** 5, *A read keeps its place*: a walk asks its next forge read in the decision that answered its last, its finished call's place still counted, so a keeping read or the read line can leave it busy partway [in flight: change 39945].
- **Departs:** 5, *A read keeps its place*, and 6, 4: a walk's next forge read, asked ahead of the read line once its place is reclaimed, still enters the forge client as a fresh read under its keeping reserve, so a walk under way whose foreground share is spent while a keeping read is due ends busy (jig's `Why::Busy`), because that reserve keeps the forge's keeping-up from starving and a priority flag on fresh reads would be a second admission policy in skein.
- **Not yet:** 6, 4: a read asked while the forge client's budget holds every class waits for it rather than ending busy [in flight: change 39945].
