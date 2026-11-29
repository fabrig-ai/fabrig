# Sharing a turn: the goal's contracts

2026-11-29. The shapes goal 21405's changes share and no other area
reads (`../draft/design-economy.md`, 4.3), binding as its delivered
design is; the goal's last change deletes this document. The design they
serve is `landing-share.md`, `../protocol/way-file.md`, 4.4 and 7.1, and
`ways/README.md`, 3 and 6.

## 1. The way file's reader

In `temper-protocol-ways`, `way_types.rs`:

- `pub enum Combine { Merge, Squash }`, a share's `combine`.
- `pub struct Share { pub alone: bool, pub with: Option<Box<[Name]>>,
  pub at_most: Option<u16>, pub combine: Option<Combine> }`, a recipe's
  `share` as written (`../protocol/way-file.md`, 4.4): `alone` false
  where left out, each other member `None` where left out.
- `Recipe` gains `pub share: Option<Share>`, read on a change and on an
  agent holding a branch; `Recipe.priority` is read on a change too.
- `WayChange` gains `pub priority: Option<u32>`, a change's own place in
  its queue, always `None` for a branch's landing, and `pub share:
  Option<Share>`. `write_change` and `read_change` keep their
  signatures; the text gains both (`../protocol/way-file.md`, 7.1).

## 2. The change's recorded way

In `temper-engine-domain-forge-vocabulary`, `change_way.rs`:

- `ChangeWay` gains `pub way: Option<Box<[u8]>>`, the work's way's name
  (1 to 32 bytes, `../protocol/temper-dir.md`, 4); `pub priority:
  Option<u32>`, the change's own; and `pub share: Option<ChangeShare>`.
- `pub struct ChangeShare { pub alone: bool, pub with: Option<Box<[Box<[u8]>]>>,
  pub at_most: Option<u16>, pub combine: Option<LandingCombine> }`,
  `LandingCombine` the vocabulary's name for the landing's `Combine`.
- In the store's current schema text, beside `ChangeWay`: `record
  ChangeShare { alone: bool with: option list 16 bytes 32 at_most:
  option u16 combine: option LandingCombine }`, and `ChangeWay` gains
  `way: option bytes 32 = none`, `priority: option u32 = none` and
  `share: option ChangeShare = none`, appended after its fields.

## 3. Who writes and who reads

- **The engine's change start** (`temper-engine-domain`'s
  `start_recovered_change`, through `temper-engine-domain-ways`'
  `work/change.rs::read`) writes `ChangeWay.way` from jig's work record
  and `priority` and `share` from the `WayChange` it reads, and sets the
  row's priority from `priority` where it is `Some`.
- **Forming** (`temper-engine-domain-forge`'s `forming.rs`) reads
  `ChangeWay.way` and `share`; **the prepare request**
  (`temper-engine-domain-translate`'s `prepare.rs`) reads
  `share.combine`.
