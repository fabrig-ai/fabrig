# derived: status

2026-12-02. Where the tree's code lags or departs from [derived.md](derived.md).

- **Not yet:** 2, 3 and 5.5: the stock agent's endpoints declare an output
  of 48,000 and a payload of 63,740, `STOCK` is T 18,431,842 and P 63,740,
  and an `agents` value that names no payload takes `STOCK`'s
  (`temper-service-core/src/derived.rs`;
  `temper-engine-service-stock/src/stock/agents.rs`) [in flight: change 30945]
- **Departs:** 5.3: temper's base sets `fleet.slots` to 32, not 40, and
  below dev's 36 (`temper-service-core/src/derived.rs`, `stock`), because
  48 calls a response put 40 slots past the engine link's u32; the code
  gives dev.fabrig.ai's workers at most 12 places. No decision of the
  user's is on record.
