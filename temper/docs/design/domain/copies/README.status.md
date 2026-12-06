# README: status

2026-12-06. Where temper's code lags or departs from [README.md](README.md).

- **Not yet:** 6, *Its account*: `WorkLlm` carries no account, so a start names none [in flight: change 36290].
- **Not yet:** 6, *Its account*: the web and the TUI send no `llm` where their person chose none [in flight: change 36297].

- **Departs:** 5, *Closing*: ctl moves the live delegates it read before
  sending the close. A delegate admitted between that read and jig's
  decision is cancelled with the chat. The close is a party's compound
  request built from a read; jig's deployment `Close`, which picks the
  delegates on the server, is not a party act.
