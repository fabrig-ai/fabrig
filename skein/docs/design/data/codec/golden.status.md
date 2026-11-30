# golden: status

2026-11-30. Where the tree's code lags or departs from [golden.md](golden.md).

- **Not yet:**
  - 1: `skein-codegen`'s `drift` module. [in flight: change 25158]
  - 1: the store's drift tests and bounds files in the crates holding its code. [in flight: change 25194]
  - 1: jig's wire's and engine cursor's drift tests and bounds files in their crates. [in flight: change 25195]
  - 1: the link's and the HTTP mapping's translations' drift tests in their crates. [in flight: change 25196]
  - 1: the reference UI's records' drift tests and bounds file in their crates. [in flight: change 25197]
  - 1: `ops`'s wire's and jig's test families' drift tests and bounds files in their crates. [in flight: change 25198]
  - 1: the worker wire's and its translations' drift tests and bounds file in their crates. [in flight: change 25209]
  - 1: the moved accounts' drift test and bounds file in their codec crate. [in flight: change 25210]

- **Departs:**
  - 1: skein-codegen's construct tests read `every-v3` from its file, because its owner is a private world whose library no other package may name (`fabrig-boundary`'s `skein_worlds` test). Decided by the goal's coordinator, 2026-11-19.
  - 1: an option whose value is an option generates `Option<Option<T>>`, which `clippy::option_option` rejects outside exported items. Only the pin, `every-v3`, nests options, and only as a public field's type, which clippy leaves alone in exported items (its `avoid_breaking_exported_api`); the lean form has no accessor or `Parts` signature for the lint to reach, so its module's declaration carries no expectation. A family that nests options in earnest takes the generator's fix first. Decided by the goal's coordinator, 2026-11-18, to keep the pin off a generator change.
