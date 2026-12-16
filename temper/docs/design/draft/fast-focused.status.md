# fast-focused: status

2026-12-16. Where the design lags or departs from [fast-focused.md](fast-focused.md).

- **Design lags:** 4.1: `skein/docs/design/testing/README.md`, 9 leaves the highs' merge open, and `Highs`' doc
  in `skein/testing/skein-heap/src/lib.rs` bounds the overcount of today's merge, not of a pass that frees a
  quarter of the table.
- **Design lags:** 3.1 and 4.2: `jig/docs/design/protocol/store/opening-owners.md`, 1 lets a shell supply
  prepared schemas to a store's open alone; the worker wire's plans, its spoken versions and each wire's layout
  parse their schemas at each start.
- **Design lags:** 3.2 and 4.8: `tools/tiers/layers.md`, 9.4 and `.config/nextest.toml`'s default filter leave
  temper's engine domain, client and one-process worlds out of the gate, keeping a list of named engine domain
  tests, the long playground tours among them.
- **Design lags:** 4.4: `temper/docs/design/client/view.md`, 1 has each view own its phrasebook; a copy made
  cheaper keeps it, and sharing words between views would change it, the view's owner's call.
- **Design lags:** 4.6: `skein/docs/design/data/codec/golden.md`, 1 puts each family's memory check in its
  owner's suite; the draft gives the sweeps a package of their inputs.
- **Design lags:** 4.7: `temper/docs/design/protocol/setup/playground-laying.md`, 6 checks the laying by laying
  it; no stored laid state exists.
- **Design lags:** 4.8: `temper/docs/design/client/journey-walks.md`, 7 asks five of the walk tool's tests to
  print twice, the same bytes.
- **Open:** 7: what follows a shortfall against the aim, and a story that can't be made cheap at the gate.
