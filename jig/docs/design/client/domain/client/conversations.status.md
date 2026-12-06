# conversations: status

2026-12-06. Where the tree's code lags or departs from [conversations.md](conversations.md).

- **Not yet:** the whole document: a committed turn's calls carry no objects or parts:
  `jig-protocol-transcript` decodes them empty.
- **Not yet:** 1, *A window kept and resumed*: a thread's window can't be taken out or resumed. [in flight: change 36574]
- **Not yet:** 4, *A kept window cut*, *A catch-up bounded by pages*: no cut to a weight, no `Thread::catch_up`, and a catch-up stages until staging fills. [in flight: change 36574]
