# D030: The conformance kit plays jig's peers

- **Kind:** tests
- **Where:** `jig/testing/jig-conformance/src/harness.rs`, `jig/tests/conformance/src/lib.rs`, `jig/tests/ops/src/conformance/ports.rs`, `jig/tests/ops/src/joint/engine.rs`, `temper/tests/conformance/src/lib.rs`
- **Seen:** 2026-10-31 at `c30cf6a03`, in the jig code-quality review (T6 "the conformance world is not drop-in", A11 F1, F2; order of work, item 18)
- **Checked:** 2026-11-30
- **Value:** medium (all adopters check jig's promises through the same peer implementations)
- **Size:** M (the kit and its adopters)
- **Status:** kept (paid by goal 19180; the file stays while temper/docs/design/draft/jig-domain-api.md cites its path, and goes with that draft)
- **Paid when:** an application adopts `jig-conformance` by naming its root, its store and its fakes; the kit answers the core's own peers itself.
- **Measure:** `awk '/pub trait Application/,/^}/' jig/testing/jig-conformance/src/harness.rs | grep -cE '^\s+fn '` (7)

## What

An adapter supplies its root's seven `Application` functions, its store's
`Durable` implementation, and its systems' fakes and protocol stand through
`Systems`. The kit plays jig's peers itself. The adopter supplies its own
store rows and their projection for the referee, its own encodings and fakes,
and the scenario data.

The root builds, steps, releases, translates released outputs and translates
engine input. The count is seven rather than the draft's five because the root
also reports work due under its own admission and connector timers, and reclaims
retired state before the kit measures the heap
(`jig/docs/design/domain/testing.md`, 5.3).

## Why it matters

The shared harness checks the same promises with the same evidence in every
application's world, instead of leaving each adopter to implement jig's peer
behaviour (`jig/docs/design/domain/testing.md`, 5.3).
