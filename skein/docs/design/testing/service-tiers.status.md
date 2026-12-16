# service-tiers: status

2026-12-16. Where the tree's code lags or departs from [service-tiers.md](service-tiers.md).

- **Not yet:**
  - 1: address-only reuse checks still do not count allocations
    for lib's reused list and UI's reused tree storage.
  - 1: the meter's highs still merge only the pairs within the least
    span a pass, not each pair within the median, so a pass frees a
    slot or two rather than a quarter of the table. [in flight: change 41564]

- **Departs:** 1: `skein/testing/skein-world/src/lib.rs` fences six
  items `cfg(unix)`, though these sections have the crate native, on
  Linux and macOS, so off unix it fails to build however it is fenced; no
  reason is recorded.
