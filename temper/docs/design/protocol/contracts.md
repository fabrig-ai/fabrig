# Contracts of the ways gallery

Provisional, 2026-11-29: the shapes goal 21403's changes share
(`../draft/ways.execution.md`, W9), binding as a delivered design section
binds. No lasting document cites it; the goal's last change deletes it.
The lasting design is `way-gallery.md`, `way-file.md`, 7.3,
`../domain/forge/change/branch-path.md`, 2.1, and
`../client/ctl/ways.md`, 3.

## 1. The gallery's table

In `temper-protocol-ways`, beside `stock_ways`:

```rust
pub enum GalleryKind { Way, Defaults, Floor, Grant }
pub struct GalleryFile { pub path: &'static [u8], pub text: &'static [u8] }
pub struct GalleryEntry {
    pub name: &'static [u8],
    pub kind: GalleryKind,
    pub line: &'static [u8],           // what it shows, in temper's words
    pub needs: Option<&'static [u8]>,  // held: what it needs; None: built
    pub files: &'static [GalleryFile], // none where held
}
pub fn gallery() -> &'static [GalleryEntry];
```

- **Order and names:** `way-gallery.md`, 2's table.
- **Paths:** `way-gallery.md`, 2, *A file's path*: `.temper/ways/NAME.toml`
  first for a way, `.temper/ways.toml`, `.temper/charters/NAME.md`,
  `settings.json`, `grant`.
- **`hand-it-over` and `milestone`** hold the same static text
  `stock_ways()` gives, one `include_bytes!` each.
- **`needs`' words,** shown on the page and in `way copy`'s refusal after
  `it needs `: pair, "a pair's own copy and its Land this"; hotfix, "a
  change's own place in its queue"; night-batch, "landings shared in
  turns"; one-landing-milestone, "a milestone holding a branch of its
  own, caught up after each landing".
- **A kind's words,** on the page and in `way copy`'s refusal: "a way",
  "a default of ways.toml", "the floor's settings", "a standing role's
  grant".

## 2. A way's path

In `temper-engine-domain-ways` (`../domain/forge/change/branch-path.md`,
2.1):

- `Start` gains `Way(Box<WayStart>)`; `WayStart`'s members are the
  derivation's own.
- `pub fn way_start(recipes: &Recipes, start: &Name) -> Option<WayStart>`,
  jig's recipes as a work's root keeps them and the name of its start
  recipe, as jig's work record keeps it (`WorkRecord.start`) and
  `Resolved.start` gives it: one owner, no parameter of temper's
  repeating it; `None` for a way that lands nothing, for a start no
  recipe has, and for recipes whose change texts don't read.
- `Opens` gains `Recipe(Box<[u8]>)`, a recipe of the way by its name. A
  `ways` document's paths open none; the clients' panel encodes one as
  opening nothing.

In `temper-engine-domain`:

- `impl Domain { pub fn work_path(&self, root: u64, party: u64,
  repository: Option<&[u8]>) -> Option<ways::Path> }`: the path of the
  work whose root is `root`, for the reader `party`, over `repository`,
  `OWNER/NAME`, of the work's project, or the one the ways document
  takes where `None`; `None` where the task holds no recipes or its way
  has no path. It reads the recipes and the start's name from jig's work
  record on `root`.

## 3. The world's helpers

In the engine's domain world, `temper/tests/engine/domain/tests/suite/forge_routes/gallery.rs`, beside `ways.rs`:

- `pub(crate) fn gallery_world(entry: &[u8]) -> World`: a world whose
  project's home has landed the gallery entry's `.temper/` files, and
  the stock's words for each charter its ways name by a stock name, read
  good before it returns; the floor's settings applied, decoded by
  `settings apply`'s decoder, where the entry has them; the models its
  recipes name in the catalogue and offered by their settings charters.
  A grant's entry lands nothing; its story starts the role.
- `pub(crate) fn assert_taken(world: &World, root: u64, party: u64,
  changes: &[u64])`: derives `work_path(root, party, None)` and asserts
  that `changes`, in the path's segment order (a goal's change, then its
  branch's landing), took its stops as `way-gallery.md`, 5 says: each
  stop drawn taken in order; one made only when needed, or one of rules
  by path alone (its small words `if NAME` or `by path`), matched only
  where the run made it; nothing taken that the path doesn't draw. A
  stop's taking is read from the change's row: its CI asked and passed,
  each gate scheduled, by number or by its way gate's recipe name, each
  role's approval asked, its repair, conflict and resolution where they
  ran, and its merge. The comparison is a function of the path and the
  stops taken alone, so its own tests need no world.
- `assert_taken`'s `party` is the reader the path's words are for: the
  person who started the work, or a role's person.

## 4. Shares

- **The world's modules:** `gallery.rs` and `gallery/hand_it_over.rs`
  are the path's world change's; each later story change adds its own
  module beside them and one `mod` line: `gallery/reviews.rs`,
  `gallery/milestones.rs`, `gallery/rules.rs`, `gallery/triage.rs`.
- **`temper-docs`' table:** the gallery's change adds `way-gallery`, the
  names' change `way-file`, each at its place in the reference block.
- **`temper-protocol-ways`' root:** the gallery's change adds its module
  and exports; the names' change its own; each keeps the other's lines.
