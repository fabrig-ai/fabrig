# waits: status

2026-11-30. Where the tree's code lags or departs from [waits.md](waits.md).

- **Not yet:** 2: a wait for a question carries no `deferral` member [in flight: change 27056].
- **Not yet:** 4 and 8: a task's document and a run's `read_task` list no received questions [in flight: change 27060].
- **Design departs:** 4: a holder's received questions are its askers' `question` waits, so a question asked of a task other than its asker's requester, which is no wait of its asker's, is not among them, where `temper/docs/design/draft/deferred-questions.md`, 8 has the holder's document list "the questions it holds". Why: such a question has no bound and can't be deferred (`../tasks/deferrals.md`, 3), so it has no deferral to show, and one record, the asker's wait, then serves the asker's and the holder's views alike; the holder's brief still shows it (`briefs.md`, 1.2). The intent holds: a coordinator sees what it deferred. The goal's design, 2026-11-30.
