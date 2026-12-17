# fast-focused: status

2026-12-17. Where the design lags or departs from [fast-focused.md](fast-focused.md).

- **Design lags:** 4.1: `skein/docs/design/testing/README.md`, 9 leaves the highs' merge open, and `Highs`' doc
  in `skein/testing/skein-heap/src/lib.rs` bounds the overcount of today's merge, not of a pass that frees a
  quarter of the table.
- **Design lags:** 3.1 and 4.2: `jig/docs/design/protocol/store/opening-owners.md`, 1 lets a shell supply
  prepared schemas to a store's open alone; the worker wire's plans, its spoken versions and each wire's layout
  parse their schemas at each start.
- **Design lags:** 3.2 and 4.8: `.config/nextest.toml`'s default filter still leaves temper's client world out
  but for three tests (the focused `system` layer keeps no accepted level; the user's figure is pending), and
  out of the engine domain and one-process worlds the tests past their layers' references (550 and 25) and the
  22 that fail (15 and 7; with the client world's 3, the 25 of the pyramid document's 1);
  `tools/tiers/layers.md`, 9.4 says why and what runs after landing instead.
- **Not yet:** 4.3: `temper/docs/design/testing/checks.md`, 1's guides are not shown to hold: the engine
  component's binary within 20 CPU s and each of its tests within 40 ms. Goal 41546 closed on 12-17 without
  measuring the binary on main at 91a8ac2a5b: its last run could run nothing, and no change was cut to measure.
  Its check counts against the goal's start were not taken either. Goal 41552 profiles and fixes each binary
  still past its guide, this one among them. What 4.3 reached: the component's HTTP fixture reads a reply's
  head, not every byte received, each turn; skein's forge setup splits its plans from their transport; the
  setup tests for tokens, replace's and create's Forgejo cases, making, adoption, the local handover, admin,
  reachable's Forgejo cases and the bound webhook play their plans instead of scripting a forge over HTTP. In
  the last batch, 38 comparable tests went from 3.29 s to 1.90 s in one process, and none of its 39 was
  removed. The user named five duplicate tests to drop and four token refusals to merge into one table on
  12-17. Left: the GitHub setup tests, the lifecycle tests and setup's takeover stories, which still script a
  forge; the owner's sign-in over HTTP in fixtures; the shared per-test engine startup; the other areas
  (limit settings, stop); and `temper-service`'s and `temper-worker-service`'s tests. The tests still driving
  HTTP are counted in `temper/docs/design/testing/checks.status.md`. On 12-17 the binary held 737 tests, not
  4.3's 689, at 170.2 G one-process (each test alone: median 454 M, 649 past 40 ms). The HTTP peer, a forge
  over HTTP and the owner's sign-in are about 6 G of it, not 4.2's 44 G; the cost sits in the first start's
  store (30.7 G), the engine's start (22.7 G), restarts to ready (18.7 G) and the limit-settings tests
  (24.7 G). A kit built once a process lowers the binary's process figure but not a test's alone figure,
  which pays its process's setup in full; a test that opens a store pays skein's owner-text prepare (about
  255 M) and its process start alone, past 40 ms whatever its kit does.
- **Design lags:** 4.4: `temper/docs/design/client/view.md`, 1 has each view own its phrasebook; a copy made
  cheaper keeps it, and sharing words between views would change it, the view's owner's call.
- **Design lags:** 4.7: `temper/docs/design/protocol/setup/playground-laying.md`, 6 checks the laying by laying
  it; no stored laid state exists.
- **Design lags:** 4.6: `skein/docs/design/data/codec/golden.md`, 1 puts each family's memory check in its
  owner's suite; the draft gives the sweeps a package of their inputs.
- **Open:** 7: what follows a shortfall against the aim, and a story that can't be made cheap at the gate.
