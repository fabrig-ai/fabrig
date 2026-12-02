# derived: status

2026-12-02. Where the tree's code lags or departs from [derived.md](derived.md).

- **Departs:** 5.3: temper's base sets `fleet.slots` to 32, not 40, and
  below dev's 36 (`temper-service-core/src/derived.rs`, `stock`), because
  48 calls a response put 40 slots past the engine link's u32; the code
  gives dev.fabrig.ai's workers at most 12 places. No decision of the
  user's is on record.
