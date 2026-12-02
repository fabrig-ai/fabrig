# copy: status

2026-12-02. Where the tree's code lags or departs from [copy.md](copy.md).

- **Departs:** 8: on an immediate quit, the terminal clears its attend
  deadline and sends no `Act::Attend { chat, leave: true }`, because
  native shutdown closes the transport in the same step. The engine's
  lease ends attendance within 90 seconds. Every other way of leaving
  sends the leave, including a staged box stop, `/new`, Left at the
  box's start and leaving for another screen.
- **Not yet:** 1, *The launchpad's box*: `llm` carries no speed the
  launchpad's picker holds [in flight: change 30815].
