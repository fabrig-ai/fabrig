# parts: status

2026-11-17. Where jig's code lags or departs from [parts.md](parts.md).

- **Not yet:** 3, *The client's contract*: `jig_client_domain::contract` has no `PartAsk`, `RowPart` or `PartFailure`, and its task queries, lines, `Tasks` and `TaskPage` no parts or ended mark.
- **Not yet:** 3, 4, 5 and 7: no part is answered `nothing`, `unreadable` also says a load found nothing, no connector sends `Freed`, and a part refused busy is made again only at its row's next mark. [in flight: change 24707]
- **Not yet:** 3, *On a watch, busy keeps what the client holds*: the client draws a busy part as not made, and the engine compares it as busy. [in flight: change 24706]
