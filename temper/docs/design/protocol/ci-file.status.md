# ci-file: status

2026-12-07. Where temper's code lags or departs from [ci-file.md](ci-file.md).

- **Not yet:** 1, 2 and 8: a repository with no `ci.toml` runs by kind 5's entry, not with no gates or tiers [in flight: change 38706]
- **Not yet:** 6 and 9: `write_ci` writes a repository's gates and tiers out, the forge writes kind 5's entry out for Ask temper, and the reader's tests write out and read back [in flight: change 38706]
