# D004: Roots keep their shapes and hand-off orders stated

- **Kind:** coupling
- **Where:** `examples/ops/domain/src`, `testing/jig-test-domain/src/lib.rs`, `testing/jig-test-domain/src/routes.rs`
- **Seen:** 2026-10-31 at `c30cf6a03`, in the jig code-quality review (T4, T2, A12 F1, F2, F4, A11 F3, F4, F5; order of work, item 11)
- **Seen:** 2026-10-31 at `1b5c98834`, in the quality run's debt list (item 11, "roots that decide")
- **Checked:** 2026-12-01 at `46c658c177`
- **Value:** high (`ops` becomes a template an application can copy)
- **Size:** L
- **Status:** kept (paid by goal 19181, `jig/docs/design/domain/root.md`, 3 and 5; the file stays while temper/docs/design/draft/jig-domain-api.md cites its path, and goes with that draft)
- **Paid when:** the user has decided the test root's store-answer queue, public reads and release order, and both roots follow the resulting shape for restart and the remaining `Now` and fleet hand-offs; shared message and document assembly lives once at its owners' boundaries.
- **Measure:** `find jig/examples/ops/domain/src -name '*.rs' -not -name 'tests*.rs' -not -path '*/tests/*' | xargs cat | wc -l` (1,894 at the check, before goal 19181's reference root)

## What

- **Order, the user's accepted choice** (2026-11-29, the default of
  `temper/docs/design/draft/jig-domain-api.md`, 18): each root's order of
  store answers and released callbacks is its own, written down as its
  tests, and temper's and the test root's store-answer queue and public
  watermark stay with their admission. `jig/docs/design/domain/root.md`,
  3 and 5 state it, with the tests that hold each order.
- **Restart and hand-offs:** no root keeps restart code or answers a
  `Now` or a fleet hand-off of the core's: the engine serves the start's
  phases, prepares runs and keeps its hosts' tables
  (`jig/docs/design/domain/engine/vocabulary.md`, 2.6 and 2.7).
- **Assembly at its owners:** a party's application document is put
  together by `assemble` from the connector that makes it
  (`jig/docs/design/domain/root.md`, 7), and the reference service's
  message is jig's charter's (`jig/docs/design/domain/hosts/charters.md`,
  1), goal 19181's last change of it.
- **The reference root** is copied again to the draft's one page
  (`jig/docs/design/domain/root.md`, 12).

## Why it matters

`jig/docs/design/rails.md`, 1.3 and 1.7 make `ops` the reference root, one shape for
every root. A root's order that is stated by tests, and a shape copied from
the reference, keep copied wiring aligned.

## What pays it back

Paid: see **What**. The file goes with the draft that cites it.
