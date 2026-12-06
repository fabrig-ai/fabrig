# waits: status

2026-12-06. Where the tree's code lags or departs from [waits.md](waits.md).

- **Not yet:** 5: a `question` wait held by its escalation link, behind the task that carries it, and its bound counted from `recount` once the link clears [in flight: change 37138].

- **Design departs:** 4: a holder's received questions are its askers' `question` waits, so a question asked of a task other than its asker's requester, which is no wait of its asker's, is not among them, where `temper/docs/design/draft/deferred-questions.md`, 8 has the holder's document list "the questions it holds". Why: such a question has no bound and can't be deferred (`../tasks/deferrals.md`, 3), so it has no deferral to show, and one record, the asker's wait, then serves the asker's and the holder's views alike; the holder's brief still shows it (`briefs.md`, 1.2). The intent holds: a coordinator sees what it deferred. The goal's design, 2026-11-30.
