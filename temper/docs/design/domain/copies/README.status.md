# README: status

2026-12-01. Where temper's code lags or departs from [README.md](README.md).


- **Not yet:** 6, *The work it started*: the `Copy { task }` watch is delivered again only when the copy's record changes, not when its work's state changes (`following.status.md`, 7) [in flight: change 28360].
- **Not yet:** 5, *Closed from the close's start*: an accept during the close's grace is admitted, its work started beneath the chat and cancelled with it at the grace's end [in flight: change 28360].
- **Departs:** 5, *Closing*: ctl moves the live delegates it read before
  sending the close. A delegate admitted between that read and jig's
  decision is cancelled with the chat. The close is a party's compound
  request built from a read; jig's deployment `Close`, which picks the
  delegates on the server, is not a party act.
