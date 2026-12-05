# fuzz-targets: status

2026-12-05. Where the design lags or departs from [fuzz-targets.md](fuzz-targets.md).

- **Design lags:**
  - 3 and 6: `skein/docs/foundation/testing-strategy.md`, 6 says each machine and decoder is fuzzed alone with `cargo fuzz`, and nothing of where its targets live or that they run off the gate.
  - 4: `skein/docs/design/net/http/testing.md`, 6 says fuzz targets run beside the fuzzy suite, and nothing of their inputs, checks or seeds.
  - 5: `skein/docs/design/oauth/issuer.md`, 9 says nothing of fuzzing.
  - 3: `skein/docs/design/testing/layout.md`, 1 names no world's `fuzz/`.
  - 6: the run's design, a `design.md` under `tools/fuzz/`, is not written.
- **Open:** whether every workspace build compiles libFuzzer's C++; whether the milestone runs each target for 60 seconds; libFuzzer's limits and the default time (Open questions).
