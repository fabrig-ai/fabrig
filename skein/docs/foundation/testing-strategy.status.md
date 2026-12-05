# testing-strategy: status

2026-12-05. Where the repository's code lags or departs from [testing-strategy.md](testing-strategy.md).

- **Not yet:** 6: no tree runs transition coverage with `cargo llvm-cov`.
- **Not yet:** 6: no machine or decoder outside skein's OAuth issuer and
  HTTP machines has a fuzz target, and no step function is fuzzed with
  recorded event sequences; the next are `tools/fuzz/design.md`, 9's.
- **Not yet:** 6: the HTTP machine worlds' and the issuer's fuzz bodies'
  failures carry what replays them (the seed, the settings, the bytes)
  on their message's first line, beside the failed check [in flight: change 34912].
- **Not yet:** 1, 8 and 8.1: no campaign runs. No sweep takes its cases through skein's seam, so a failing case names its seed only where its test prints one, and no tree has a campaign pair or `tools/tiers/campaign` (`temper/docs/design/draft/fuzzy-campaigns.md`, 4, 5 and 9).
- **Not yet:** 8: no world draws agents, so none keeps a capture to pin (`temper/docs/design/draft/misbehaving-agents.md`, 4.4).
