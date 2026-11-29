# A way's gates as written: the goal's contracts

2026-11-29. The shapes goal W8's changes share and no other area reads
(`temper/docs/design/draft/design-economy.md`, 4.3), while the goal
runs: a way's gate's `lens`, `advisory` and `freshness` and a defaults'
rule's `unless_only`, from the reader to the forge. Its last change
deletes this document. The lasting design is
`temper/docs/design/protocol/way-file.md`, 3, 6 and 7.1, and
`temper/docs/design/domain/ways/README.md`, 7.

## 1. The reader's values

In `temper-protocol-ways`'s `way_types.rs`, which
`temper-protocol-temper-dir` re-exports:

- `Recipe` gains `lens: Option<Box<[u8]>>`, `advisory: Option<bool>`
  and `freshness: Option<Freshness>`, each as written or left out.
- `DefaultRule` gains `unless_only: Option<bool>`.
- `WayGate` gains `advisory: bool`, `freshness: Freshness` and
  `lens: Option<Box<[u8]>>`. The resolution fills them from the gate's
  recipe, a way's or `ways.toml`'s `[tasks]`: left out, `false`,
  `Freshness::Clean` and none. `read_change` reads a text without them
  as `false`, `Freshness::Exact` and none.
- `WayRule` gains `unless_only: bool`, from its `DefaultRule`, left out
  `false`.

`Freshness` is `way_types.rs`'s own, an approval's.

## 2. The forge's values

In `temper-engine-domain-forge-vocabulary`'s `change_way.rs`:

- `WayGate` gains `blocking: bool`,
  `freshness: temper_engine_domain_forge_change::Freshness` and
  `lens: Option<Box<[u8]>>`, the lens 1 to 120 bytes.
- `WayPathRule` gains `unless_only: bool`.

The store's records of the same names,
`temper/crates/temper-protocol-store/schema/store-v25.schema`, gain the
same fields with what a row before them meant: `blocking: bool = true`,
`freshness: Freshness = exact`, `lens: option bytes 120 = none`, and
`unless_only: bool = false`.

## 3. The join

`temper-engine-domain-ways`'s `work/change.rs`, `read`, makes the forge's
values from the reader's: `blocking` is `!advisory`, `freshness` by its
name, and `lens` and `unless_only` as read. Until the change joining
them, the forge's change fills them there with what every way's gate
meant before: blocking, exact, no lens and not `unless_only`.
