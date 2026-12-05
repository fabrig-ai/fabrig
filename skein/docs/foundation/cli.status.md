# cli: status

2026-12-05. Where the repository's code lags or departs from [cli.md](cli.md).

- **Not yet:** 9: `judged` (`tests/boundary/src/cli.rs`) passes a fuzz
  target's exception that matches nothing, and the boundary's tests pin
  that. [in flight: change 34864]
- **Departs:** 9: check 5 counts a declared variable's own table row as a
  read or set, so a declaration that nothing reads or sets passes.
