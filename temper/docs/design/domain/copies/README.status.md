# README: status

2026-12-05. Where temper's code lags or departs from [README.md](README.md).

- **Not yet:** 2, *Its record*: the copy's record keeps no count of sent files and no record of files sent [in flight: change 35826].
- **Not yet:** 2, *Its record*: the copy's record keeps no count of handed files [in flight: change 35827].
- **Not yet:** 6, *`temper ctl task show TASK`*: no handed or sent files are listed [in flight: change 35828].
- **Departs:** 5, *Closing*: ctl moves the live delegates it read before
  sending the close. A delegate admitted between that read and jig's
  decision is cancelled with the chat. The close is a party's compound
  request built from a read; jig's deployment `Close`, which picks the
  delegates on the server, is not a party act.
