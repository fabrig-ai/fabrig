# ways: contracts

2026-11-29. The shapes goal 21406's changes share while it runs
(`../../draft/ways.execution.md`, W13: a gathering landing whole, and
catch-ups by way), which no lasting document cites. Its last change
deletes it.

## 1. The reader's types

In `temper-protocol-ways`, `way_types.rs`, made by the reader's change
and read by the resolution's, the forge's and the path's:

- `pub enum CatchUp { WhenNeeded, AfterEachLanding }`, deriving `Clone,
  Copy, Debug, PartialEq, Eq` as `Into` does: a branch's `catch_up`
  (`../../protocol/way-file.md`, 4.2).
- `Recipe.catch_up: Option<CatchUp>`: as written, `None` where left out;
  `Some` only on a recipe holding a branch.
- `Recipe.holds: Option<Holding>` holds `Some(Holding::Branch)` on an
  `Executor::Gathering` recipe that writes `holds = ["branch"]`, with its
  `into`, `gates`, `landing` and `share` as an agent's branch's; a
  gathering's `into` is never `Into::Parent`.
- `WayChange.catch_up: CatchUp`: the change text's, written and read as
  `../../protocol/way-file.md`, 7.1 says, `WhenNeeded` where the text
  leaves it out and on every change's text.

## 2. The base of a held branch

One reading of where a held branch lands, used by its making, its
catch-ups and its closer alike: the forge route's
`work_change::destination` over the holder's recipe change text, the
repository's landing branch for `Into::Base` or no text, the branch its
immediate requester holds for `Into::Parent`. A change that needs it
elsewhere calls that function, and changes it only for every caller.
