# testing: status

2026-11-30. Where smith's code lags or departs from [testing.md](testing.md).

- **Not yet:**
  - 6: the agent, run and host worlds' calls of the shared checks.
  - 6: job ends paired across the event stream (they are paired on the
    domain's facts only), state-digest replay (skein has none), and,
    with contained trees, containment (`testing-tiers.md`, 2).
  - 7: the chat store's layout cases run over a real directory in
    `smith-local-protocol::suite`, not on the fake disk.
    [in flight: change 13947]
  - 7: the event goldens and the values that write them are not yet in
    `testing/smith-events-fixtures`. [in flight: change 25174]
  - 7: the families' drift and bounds run in `tests/codecs`, reading the
    generated code by path, not in the crates that hold it.
    [in flight: change 25175]
