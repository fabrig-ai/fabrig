# deferred-questions: status

2026-12-04. Where the design lags or departs from [deferred-questions.md](deferred-questions.md).

- **Design lags:** none: the milestone's three goals have landed (`deferred-questions.execution.md`, 1).
- **Design departs:**
  - 4, 5 and 10: no deferral ends dead for a circle closed later, since none can close: every edge out of a holding is its deferral, made only by an admission that refuses a circle, and a pass-up or a move starts the holding afresh with none. A walk that would reach past `tasks.tree_tasks` holdings admits the deferral, its bound behind it (`jig/docs/design/domain/tasks/deferrals.md`, 3). The intent holds: no circle of deferrals stands. The goal's design for 3 to 7, 2026-11-30.
  - 11: the previous build's store reads a question open at its first holder whose word that holder's inbox no longer holds as seen, where the draft reads every question as unseen; a passed-up holding is read as unseen (`jig/docs/design/domain/tasks/deferrals.md`, 2). Why: only a fence takes a question's word, so a run saw it, and read as unseen it would have no delivery to wake on and no reminder; read as seen, it is reminded once at the first start (`jig/docs/design/domain/tasks/stuck.md`, 6). The goal's design for 3 to 7, 2026-11-30.
  - 8, *The holder's side*: a holder's received questions are its askers' `question` waits, so a question asked of a task other than its asker's requester, with no bound and no deferral to show, is not among them; the holder's brief still shows it (`jig/docs/design/domain/engine/waits.status.md`). The goal's design for 8, 2026-11-30.
  - 8, *A relay shows the upstream deferral*: no relay's `step` wait names the deferral; the change task's own `question` wait carries it, and `change show` prints it on the question's line, since a deferral sends the asker nothing for a step to follow (`temper/docs/design/domain/forge/waits.status.md`). The goal's design for 8, 2026-11-30.
  - 8, *The asker's own wait*: a client at the layout before the `deferral` member is refused at its hello and reloads, rather than showing the wait without it, since clients are not bridged (`jig/docs/design/client/domain/contract/documents.status.md`). The goal's design for 8, 2026-11-30.
  - 9: the stock coordinator prioritizes answering implementers, subscribes to a dependency that blocks an answer, and parks only the work an unresolved choice names. Deferral remains available through `message`. The user chose Fabrig’s question guidance for stock on 2026-12-04 (`../domain/agent/charter.md`, 4).
- **Open:** none.
