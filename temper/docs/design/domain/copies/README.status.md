# README: status

2026-12-03. Where temper's code lags or departs from [README.md](README.md).

- **Not yet:** 6: a chat started by the clients' wire's `StartChat`, in place of `StartWork` naming the `chat` command [in flight: change 31927]
- **Departs:** 5, *Closing*: ctl moves the live delegates it read before
  sending the close. A delegate admitted between that read and jig's
  decision is cancelled with the chat. The close is a party's compound
  request built from a read; jig's deployment `Close`, which picks the
  delegates on the server, is not a party act.
