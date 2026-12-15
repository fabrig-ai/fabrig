# connection-webhooks: status

2026-12-15. Where the tree's code lags or departs from [connection-webhooks.md](connection-webhooks.md).

- **Not yet:** 1.5: a first poll that finds the log empty keeps no guid,
  so the next poll takes the first deliveries for the past; a delivery
  whose read fails is passed over, the kept guid moving past it; a hint
  the owner refuses after the puller's next step is dropped; and neither
  `Fact::Delivering` nor `Fact::LogFailed` is said (`puller.rs`,
  `component/puller.rs`) [in flight: change 40919].
