# README: status

2026-12-12. Where temper's code lags or departs from [README.md](README.md).

- **Not yet:** 3: "Copy save failed" stands alone, naming no why
  [in flight: change 40356].


- **Departs:** 5, *Closing*: ctl moves the live delegates it read before
  sending the close. A delegate admitted between that read and jig's
  decision is cancelled with the chat. The close is a party's compound
  request built from a read; jig's deployment `Close`, which picks the
  delegates on the server, is not a party act.
