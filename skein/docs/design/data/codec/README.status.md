# codec: status

2026-12-02. Where skein's code lags or departs from [README.md](README.md).

- **Not yet:**
  - 2: the other families with a codec crate apart from their owner keep their schema texts in the owner and run their drift tests outside the codec crate, until `temper/docs/design/draft/archive/own-files.execution.md`, 1.2.
- **Not yet:** 5: jig's store keeps no text of a job spec's layout, and a spec names none (jig's `protocol/store/job-specs.md`). [in flight: change 30605]

- **Design departs:** 4: `Record`'s and `Field`'s methods keep their `limits` in every implementation, though a declaration that reaches no limit, and a scalar's field, read none. The request asked that no unused parameter be passed; a trait's method has one signature for every implementation, which a nested field's call and a frame's writer rely on, so the parameter stays there alone, and the module's own functions and the translation (`maps.md`, 4.1) take only what they read. Decided by the codec debt goal's designer, 2026-11-23.
