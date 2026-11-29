# codec: status

2026-11-29. Where skein's code lags or departs from [README.md](README.md).

- **Not yet:**
  - 2: skein-oauth's schema text is in skein-oauth and its drift test in skein-oauth-world, not in skein-oauth-codec. [in flight: change 24554]
  - 2: the other families with a codec crate apart from their owner keep their schema texts in the owner and run their drift tests outside the codec crate, until `temper/docs/design/draft/own-files.execution.md`, 1.2.

- **Design departs:** 4: `Record`'s and `Field`'s methods keep their `limits` in every implementation, though a declaration that reaches no limit, and a scalar's field, read none. The request asked that no unused parameter be passed; a trait's method has one signature for every implementation, which a nested field's call and a frame's writer rely on, so the parameter stays there alone, and the module's own functions and the translation (`maps.md`, 4.1) take only what they read. Decided by the codec debt goal's designer, 2026-11-23.

