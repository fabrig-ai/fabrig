# loads: status

2026-12-06. Where the tree's code lags or departs from [loads.md](loads.md).


- **Not yet:** 1: a page whose first row passes the asker's decoded bytes trips the progress assertion rather than refusing as `Cause::RowPastPage`. [in flight: change 3113]
  the reference-binary crash and fake-store gaps remain `testing.status.md`, 1.
- **Not yet:** 3: a page counts the rows it skips or leaves out among its rows, and the store checks no task query key, the engine filtering after the page is cut [in flight: change 36861].
- **Not yet:** 3 and 4: no index of ended tracked tasks by project is saved [in flight: change 36860], nor serves a tracked task query [in flight: change 36865].
