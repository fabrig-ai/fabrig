# events: status

2026-11-30. Where smith's code lags or departs from [events.md](events.md).

- **Not yet:**
  - 3.2: no producer writes `containment: "trees"`. The
    vocabulary has it (`smith-events`' `Containment::Trees`), and every
    process writes `groups`, since commands run in process groups
    (agent.md, section 3).
  - 8: the goldens are `smith-events`' and the values that write them
    smith-codecs-world's, whose drift test reads them by path, as other
    packages' tests do. [in flight: change 25174]
- **Departs:** 6: `smith-events/src/read.rs`, `tokenize`, drives a
  tokenizer over one whole line by hand, with its own step bound, where
  `skein/docs/design/data/json.md`, 5.3 gives one whole buffer to `parse` or a
  `Feed`, and the user's request of 11-04 asked that no step crate
  outside skein-json do so. No reason is recorded, and no debt item
  holds it.
