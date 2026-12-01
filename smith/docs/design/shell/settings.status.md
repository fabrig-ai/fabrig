# settings: status

2026-12-01. Where the tree's code lags or departs from [settings.md](settings.md).

- **Not yet:** 1.2: `[workspace]`'s conventions take `checks`, not `hooks` (`smith-local-shell/src/settings/schema.rs`) [in flight: change 28938].

- **Not yet:**
  - 1.2: the account option remains `commands.status.md` (Not yet, the whole document).
  - 1.2: the `anthropic` preset names an account, its endpoint's
    `account = 'anthropic'` and `[accounts.anthropic]` with `variable =
    'ANTHROPIC_API_KEY'` (`smith-local-shell/src/presets.rs`), where no
    preset names one.
