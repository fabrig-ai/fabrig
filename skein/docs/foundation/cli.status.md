# cli: status

2026-12-01. Where the repository's code lags or departs from [cli.md](cli.md).

- **Not yet:** 3, 9: check 3 refuses `required-features` and any `features` key in a member's manifest, and jig-domain-core's `test-access` feature, the last feature a member declares, is gone with its exception. [in flight: change 28352]

- **Departs:** 9: check 5 counts a declared variable's own table row as a
  read or set, so a declaration that nothing reads or sets passes.
