# steady-pages: status

2026-11-29. Where the design lags or departs from [steady-pages.md](steady-pages.md).

- **Design lags:**
  - 4: `../client/pages/work.md`, 1 reads the needs' selection again at each `Changed` of the rail's `inbox` watch, not from the project's.
  - 5: `../client/pages/home.md`, 1.1 draws `status` only once the look has ended, and reads Home's needs by the project, then each card; `../client/pages/home-decisions.md`, 1 reads a task per decision; `../client/forge/records.md`, 6 and 11: the `decided` document carries no task's title, lineage or ending, and `status` counts the queue from the `changes` view.
  - 6: skein's `ui/web/effects.md`, 1 lets a hidden tab's stream go after a minute, whatever its connection, as any drop; jig's `client/domain/client/watches.md` names no resume: a stream let go is a drop, its watches reopened one by one as they back off, not in one batch.
  - 7: no design names a budget for Home's load, for an open page's updates, or for a tab's return.
- **Design departs:** 5: an inbox row whose object's read would load from the store carries no card, and the client reads that card as before (jig's `client/domain/contract/cards.md`, 3): a watch's making waits on no load for a card, and a need waits on a live task, so every need's card comes. A cut card text is continued by the reads that already hold it whole, a task's activity or `task_text`, with no new read. Decided by goal S1's designer, 2026-11-29, within the draft's intent.
  - 5: a card is bounded, 64 KiB in jig's standard profile, and a card past it is left off its row, the row saying so apart from a row with no card (jig's `client/domain/contract/cards.md`, 3): a proposal's texts are bounded each, so one card could pass a page's whole document bytes. Every card a load or a delivery leaves off is read in the page's one exchange with its other reads (4), never a request per card, so Home's and Work's counts stay what 5 says however many are left off; a focused test at the client's bounds draws such a row whole after that one exchange, jig's side in S1, the pages' in S2. Decided by the requester, 2026-11-29, answering goal S1's question on a card larger than a page's document.
- **Open:** 10, each question with its default.
