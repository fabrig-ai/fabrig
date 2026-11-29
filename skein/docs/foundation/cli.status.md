# cli: status

2026-11-29. Where the repository's code lags or departs from [cli.md](cli.md).

- **Not yet:** 8: temper's references are under `temper/docs/design/cli/`, with a common environment page, each binary's environment document leaving out what two or more of temper's binaries read, and the tests read them there [in flight: change 24569].
- **Not yet:** 8: skein's test document and smith's environment document are under their trees' `docs/design/cli/` [in flight: change 24570].
- **Not yet:** 9: check 5 reads the environment documents under each tree's `docs/design/cli/`, not in the crates' `reference/` [in flight: change 24571].
- **Departs:** 9: check 5 counts a declared variable's own table row as a
  read or set, so a declaration that nothing reads or sets passes.
