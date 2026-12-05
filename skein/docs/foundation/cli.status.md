# cli: status

2026-12-05. Where the repository's code lags or departs from [cli.md](cli.md).

- **Not yet:** 9: neither check 1 nor the fail-stop check names the
  issuer world's four fuzz targets as exceptions. [in flight: change 34725]
- **Not yet:** 9: neither check 1 nor the fail-stop check names the HTTP
  world's three fuzz targets, and a fuzz target's exception that matches
  nothing fails its check. [in flight: change 34834]
- **Departs:** 9: check 5 counts a declared variable's own table row as a
  read or set, so a declaration that nothing reads or sets passes.
