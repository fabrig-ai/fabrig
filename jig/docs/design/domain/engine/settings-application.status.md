# settings-application: status

2026-12-07. Where the tree's code lags or departs from [settings-application.md](settings-application.md).

- **Not yet:** 1, *A connector's changes at a start*: `settings::Up::Defaults` carries no changes, and a start makes no release revision for a connector's own change. [in flight: change 37988]

- **Not yet:** 1: validation of declared application kinds against
  configured limits before construction is missing, because
  `jig-domain-core/src/settings.rs`, `Current::new`, expects the capacity to
  be representable instead of returning a named configuration refusal; the
  bounds check takes limits without declared kinds. No reason is recorded.
