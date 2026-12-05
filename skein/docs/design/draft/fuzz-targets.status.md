# fuzz-targets: status

2026-12-05. Where the design lags or departs from [fuzz-targets.md](fuzz-targets.md).

- **Design lags:**
  - 3 and 6: `skein/docs/foundation/testing-strategy.md`, 6 says each machine and decoder is fuzzed alone with `cargo fuzz`, and nothing of where its targets live or that they run off the gate.
  - 4: `skein/docs/design/net/http/testing.md`, 6 says fuzz targets run beside the fuzzy suite, and nothing of their inputs, checks or seeds.
  - 5: `skein/docs/design/oauth/issuer.md`, 9 says nothing of fuzzing.
  - 3: `skein/docs/design/testing/layout.md`, 1 names no world's `fuzz/`.
  - 6: the run's design, a `design.md` under `tools/fuzz/`, is not written.
- **Design departs:**
  - 5.5: the `state` target checks a third case beside the draft's two. Its nonce is the rest of the input, which no bound limits, so a long one takes the query past `request_bytes`, and that query is refused `Malformed` before its state is read (`skein/docs/design/oauth/issuer.md`, 4). The draft's two cases hold for a query within the bound. An empty state or nonce is an absent one, as that section says, so the authorization holds none. Decided by the issuer goal's designer, 2026-12-05: the draft's input bounds no nonce, and its intent, that a state survives, holds.
