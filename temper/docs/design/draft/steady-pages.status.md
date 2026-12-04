# steady-pages: status

2026-11-30. Where the design lags or departs from [steady-pages.md](steady-pages.md).

- **Design departs:** 5: an inbox row whose object's read would load from the store carries no card, and the client reads that card as before (jig's `client/domain/contract/cards.md`, 3): a watch's making waits on no load for a card, and a need waits on a live task, so every need's card comes. A cut card text is continued by the reads that already hold it whole, a task's activity or `task_text`, with no new read. Decided by goal S1's designer, 2026-11-29, within the draft's intent.
  - 5: a card is bounded, 64 KiB in jig's standard profile, and a card past it is left off its row, the row saying so apart from a row with no card (jig's `client/domain/contract/cards.md`, 3): a proposal's texts are bounded each, so one card could pass a page's whole document bytes. Every card a load or a delivery leaves off is read in the page's one exchange with its other reads (4), never a request per card, so Home's and Work's counts stay what 5 says however many are left off; a focused test at the client's bounds draws such a row whole after that one exchange, jig's side in S1, the pages' in S2. Decided by the requester, 2026-11-29, answering goal S1's question on a card larger than a page's document.
  - 5, *The budget*: a cold open of Home whose needs watch's first delivery leaves cards off their rows takes one more exchange, for all of them, after that delivery (`../client/pages/home.md`, 1, *Its budget*): which cards are left off is known only from it. Decided by goal S2's designer, 2026-11-30, within the requester's ruling above that no card costs a request of its own.
  - 4, 5 and 7: Work and Home complete a cut live list by cursor after
    the watch window, at most one traversal start per list every two
    seconds, never on a timer alone. A first cut list's counts wait for
    those reads, outside the two-wave window budget; a changed cut list
    may take more than one exchange. A whole live window still needs no
    follow-up. This is free's request to read beyond the live window,
    2026-12-04 (`../client/pages/work.md`, 1, *Complete live lists*).
- **Open:** 10, each question with its default.
