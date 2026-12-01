# hooks: status

2026-12-01. Where temper's code lags or departs from [hooks.md](hooks.md).

- **Not yet:** 4.1, 4.2, 4.3, 5 and 6: smith's `checks` tombstone, the landing record's `merge_job`, `close_job` and `check_timeout_ms` tombstones and `JobSpec`'s `fallback` are still in their texts, and the items' ceiling is still `droppable` [in flight: change 29273].
- **Not yet:** 5 and 6: a settings file at format 1 still reads `merge_job`, `close_job` and `check_timeout_ms` with a notice, and refuses them at format 2 alone [in flight: change 29274].
