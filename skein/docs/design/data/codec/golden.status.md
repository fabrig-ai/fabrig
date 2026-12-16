# golden: status

2026-12-16. Where the tree's code lags or departs from [golden.md](golden.md).

- **Not yet:** 1: temper's memory sweep still runs in `temper-codecs-world`, whose suite also depends on the forge's and io's packages, and no package names each package holding the texts it checks. [in flight: change 41647]
- **Departs:**
  - 1: an option whose value is an option generates `Option<Option<T>>`, which `clippy::option_option` rejects outside exported items. Only the pin, `every-v3`, nests options, and only as a public field's type, which clippy leaves alone in exported items (its `avoid_breaking_exported_api`); the lean form has no accessor or `Parts` signature for the lint to reach, so its module's declaration carries no expectation. A family that nests options in earnest takes the generator's fix first. Decided by the goal's coordinator, 2026-11-18, to keep the pin off a generator change.
