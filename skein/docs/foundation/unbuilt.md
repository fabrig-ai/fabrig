# Unbuilt: the foundation

Asked for and not built, one line each, naming the foundation document that asks for it (`DESIGN.md`).

- No tree runs transition coverage, the function coverage of a state machine's handlers over a run with `cargo llvm-cov`, which lists the transitions exercised and those never reached. From `testing-strategy.md`.
- No machine or decoder outside skein's OAuth issuer and HTTP machines has a fuzz target, and no step function is fuzzed with recorded event sequences; the next targets named are `skein-oauth`'s callback, token answer and ID token, `skein-json` against `skein-json-kit`'s reference reader, `skein-deflate` and gzip, the codec decoders behind the browser's connection, and the HTTP client's compressed bodies. From `testing-strategy.md`.
- The HTTP machine worlds' and the OAuth issuer's fuzz bodies don't carry, in a failure's message beside the failed check, what replays it (the seed, the settings, the bytes). From `testing-strategy.md`.
- No campaign runs the fuzzy suite's sweeps after landing with fresh seeds: `tools/tiers/campaign` and each tree's `campaign-<tree>` pair exist, but no runner runs them, so a campaign runs only by hand. From `testing-strategy.md`.
