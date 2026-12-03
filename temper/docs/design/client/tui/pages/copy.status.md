# copy: status

2026-12-03. Where the tree's code lags or departs from [copy.md](copy.md).

- **Not yet:** 1, *The other starts*, and 2: `/draft` stands, and the browser's chat page watches no copy [in flight: change 32091].
- **Not yet:** 1, *The other starts*: `/goal` stands [in flight: change 32092].
- **Departs:** 8: on an immediate quit, the terminal clears its attend
  deadline and sends no `Act::Attend { chat, leave: true }`, because
  native shutdown closes the transport in the same step. The engine's
  lease ends attendance within 90 seconds. Every other way of leaving
  sends the leave, including a staged box stop, `/new`, Left at the
  box's start and leaving for another screen.
