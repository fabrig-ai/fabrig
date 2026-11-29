# Contracts: waits through a forge's outage

The goal's own document, 2026-11-29 (`../../draft/design-economy.md`,
4.3): the shapes the goal's changes share while they build
`keeping-up.md`, 5 (*The outage is recorded*), `waits.md`, 2 (*Behind
an outage*, *An outage moves a bound by its gap*, *Waiting on the fresh
reads*), `change/stalls.md`, 1 and 2.2, `../landing-waits.md`, 3 and
jig's `domain/engine/waits.md`, 5. No lasting document cites it; the
goal's last change deletes it.

## 1. The bound's reason and the things

- **jig's reason:** `jig_domain_contract::ops::Unbounded` gains a unit
  variant `Outage`, after `OperatorHold`; the client's
  `jig_client_domain::contract::waits::Unbounded` gains the same. On
  jig's client wire (`jig-client-protocol-wire/schema/client-v45.schema`)
  it is the enumeration's last variant, tag 4, and on temper's client
  wire `LandingWaitUnbounded` (`temper-client-protocol-wire/schema/client-wire-v1.schema`)
  gains `Outage` last, tag 4. A variant added is a change no converter
  needs (jig's `protocol/channel/layouts.md`, 6).
- **Its words:** text `no bound: behind an outage`, JSON `"outage"` in
  `{"none": …}`, the page's "behind an outage"
  (`../../client/ctl/results.md`, 1 and 2; `../../client/pages/waits.md`, 2).
- **The things:** `temper_client_protocol_wire::waits::THING_FORGE` (8)
  names the outage's forge, as today; a new
  `pub const THING_FRESH_READS: u32 = 13;` beside it names a forge's
  fresh reads after a start, `thing_name` giving `forge` and
  `thing_suffix` giving `'s fresh reads`: `forge 1's fresh reads`.

## 2. The outage record

In `temper-engine-domain-forge`'s module `domain::outage`
(`src/outage.rs`), beside its `observed`:

```rust
/// A forge's current outage: its start, monotonic and wall
/// (temper/docs/design/domain/forge/keeping-up.md, 5).
pub(crate) fn since(d: &Domain, forge: u16) -> Option<(Time, Wall)>

/// How long the forge's outages recorded since the engine's start overlap
/// `from..to`, the current one counted up to `to` (keeping-up.md, 5).
pub(crate) fn within(d: &Domain, forge: u16, from: Time, to: Time) -> Duration

/// The same, for an interval in wall time, such as a stored `Change.since`.
pub(crate) fn within_wall(d: &Domain, forge: u16, from: Wall, to: Wall) -> Duration

/// The record of a wait behind the forge's current outage (waits.md, 2), for a
/// procedure at `step` whose own wait began at `own`; `None` outside an outage.
pub(crate) fn behind(d: &Domain, forge: u16, step: u32, own: Wall) -> Option<jig_domain_core_vocabulary::waits::Reported>
```

- `behind` gives kind `WaitKind::Step`, object `WaitObject::Procedure {
  step, things: [Thing { what: THING_FORGE, number: forge, owner: None }] }`,
  *since* the later of the outage's wall start and `own`, bound
  `ReportedBound::None(Unbounded::Outage)`.
- At each outage's start and end, the forge publishes again the waits of
  every live change, landing and closer whose repository is on that
  forge (`crate::waits::publish`), so no report stands from before the
  edge, and its deadlines are computed again.
- For the worlds' inspection adapter: `Domain::inspection_outage(&self,
  forge: u16) -> Option<Wall>`, the current outage's wall start.

## 3. The reports that use them

- **Behind an outage:** a change's, a landing's and a closer's report
  takes `outage::behind` for a wait whose bound is a clock or a figure
  (`waits.md`, 2), its forge the procedure's repository's.
- **A bound an outage moved:** reported `ReportedBound::At { at, then }`,
  `at` the bound's instant with `within` (or `within_wall`) of the
  outage time after the clock's start added.
- **The fresh reads' wait:** kind `WaitKind::Step`, object
  `WaitObject::Procedure { step, things: [Thing { what: THING_FRESH_READS,
  number: forge, owner: None }] }`, *since* `Domain.restore_started`,
  bound `At { at: that since plus the step figure plus the outage time
  within it, then: AtBound::Hold }`. A change's step is its state's
  code; a landing's is 211, `read` (`waits.md`, 3).
