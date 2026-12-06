# The full-screen shell

Provisional, 2026-11-07. The design of `skein-ui-screen` and
`skein-ui-screen-terminal`: skein-ui's shell for a person at a terminal
who works in it full screen. It lays the view's tree (tree.md, section 1)
out on a grid of cells, placing regions by their names (README.md, section
8) in the colours, glyphs and borders of a theme the application gives,
and reads a person's keys as acts on nodes (README.md, section 6). It says
what its parts are, the theme, how a frame is laid out, the keys, the
terminal and its ways out, and how it is tested. What is left for later
is in `screen.md`, section 10, what is open in `screen.md`, section 11.

## 1. In one page

- **The tree as a frame, a key as an act.** The renderer lays the whole
  tree out as a frame, a grid of cells the window's size; the key reader
  turns a key into one of skein-ui's acts on a node (README.md, section 6),
  a move of the focus, or closing.
- **Every application's.** It names no application: an application's
  full-screen client is its state, its view and its theme, composed
  with this shell under its own host. Its look is the theme: colours,
  glyphs and borders for the application's style tokens and regions, and
  where each region goes (section 3).
- **Regions placed by name, never by order.** The theme places a
  region at the top, in the body, or at the bottom, framed or not, its
  children on lines or spread along one row. The rest of the tree is the
  body, which scrolls to keep the focus in view.
- **By role, as the text shell says it.** Each role is laid out with the
  text shell's words and marks (text.md, section 5), wrapped at its
  region's width, without its numbers: here a person moves a focus and
  presses keys. States and properties stay words, since nothing a person
  must know is said by a colour alone (README.md, section 8).
- **Keys, not lines.** Tab and the arrows move the focus, Enter and Space
  act on it, typed and pasted text edits the focused field, a node's
  shortcut presses it (README.md, 6.1), and Ctrl+C closes.
- **The terminal left as it was found.** The terminal enters the
  alternate screen, hides the cursor and takes pastes whole; on every
  way out it writes the same bytes that undo it, a panic's included,
  and the startup's modes are set back (`terminal.md`, section 1).
- **Pure where it can be.** The renderer, the key reader, the key
  decoder and the drawing of a frame as bytes are step code, bounded by
  the most cells a frame holds; the terminal is ordinary Rust on skein's
  io, driven by the application's host.
- **Tested by golden frames,** printed as text with their paints, every
  key on every kind of focus, and the terminal on skein's simulated
  machine (section 9).

## 2. In skein

| Crate | Kind | Holds | Depends on |
|---|---|---|---|
| `skein-ui-screen`, `crates/skein-ui-screen` | step code under the subset, `no_std` with `alloc` | the theme (section 3), the frame and its print (section 4), the focus, the renderer (section 5) | `skein-ui`, `skein-lib` |
| `skein-ui-screen-terminal`, `crates/skein-ui-screen-terminal` | the key decoder, the key reader and the drawing: step code; the terminal: ordinary Rust, as shells are (../../foundation/programming-model.md, 10.2) | the keys (`keys.md`), the drawing (`screen.md`, section 7), the terminal (`terminal.md`, section 1) | `skein-ui-screen`, `skein-ui`, `skein-lib`, `skein-io` |
| `tests/ui-screen`, `skein-ui-screen-tests` | test crate | the terminal on the simulated machine (section 9) | |

Both forbid `unsafe`. The startup that sets the terminal's input raw and
keeps its modes is skein-shell's (../runtime/shell-startup.md, 1.3); the hook that leaves the
terminal at a panic is skein-fail-stop's (../../foundation/programming-model.md, section 2).

```
a person at a terminal, full screen
  ▲ bytes out: frames, entering, leaving    ▼ bytes in: keys, pastes; the window resized
skein_ui_screen_terminal::Terminal       the raw input as a read pipe, the output as a write pipe, on skein's io
  ▲ frames                                  ▼ keys; the window's size
the application's host                   its loop over skein-shell's drive: its steps, its view, the renderer, the key reader
```

It is one of skein-ui's shells (shells.md), beside the text shell
(text.md) and the browser parts (web/README.md). The fake person reads the
same tree, not a frame (testing.md, 1.1).

## 3. The theme

`skein_ui_screen::Theme`, which the application gives whole, with no
defaults. An application with a dark and a light look gives the one its
host chose (its own design says how).

- **A paint,** `Paint`: a foreground and a background colour, each a
  24-bit `Rgb` or none, and the attributes bold, dim, italic, underline
  and reverse. A paint laid over another (`Paint::over`) takes each
  colour it names and adds each attribute it sets; none leaves the one
  under it.
- **The terminal's default,** a colour of its own: a cell's colour that
  is none is the terminal's own default text or background, kept as such
  in the frame and its print (section 4) and never resolved to an `Rgb`,
  and drawn as SGR 39 or 49 (section 7). A theme whose base names no
  colour leaves the terminal's ground and body text showing, and paints
  only what its regions and tokens name.
- **The base,** the paint of every cell before anything is laid on it.
- **A region's look,** `RegionLook`, at most one per region (README.md,
  section 8):
  - *its place,* `Place`: `Top`, `Body` or `Bottom` (5.2), or `Side {
    percent }`, beside the body at its end, `percent` of the frame's
    width (5.2, *A side region*);
  - *its arrangement,* `Arrange`: `Lines`, each child on lines of its
    own, or `Spread`, its children along one row (5.3);
  - *its border,* `Border` or none: four corners, a glyph across and one
    down, their paint, whether the region's first level-1 heading is
    drawn in its top border, as its title, and whether it has sides
    (`sides`): a box with them, or with none two rules, a row of the
    glyph across above the region and one below it, across the frame's
    width, with no corners and no glyph down (5.2);
  - *its padding,* the columns kept clear inside each side;
  - *its paint,* laid over the base for every cell of the region.
  A region with no look is laid in the body, as any other node is.
- **A style token's look,** `StyleLook`: its paint, laid over its
  region's on the node that carries the token and every node under it,
  the nearest token's last. A token with no look paints nothing. It also
  says, for the node that carries it:
  - *its alignment,* `Align`: `Start`, or `End`, its lines laid flush
    with the end of their room, and in a border's title at the border's
    end (5.2);
  - *a band* (`band`): each row its lines take painted across its
    region's inner width, so that a background shows as a band from the
    region's inner start to its inner end (5.3);
  - *a label* (`label`): whether a text field or a text area under it
    lays its name before its value, as by default, or not (5.4);
  - *a mark* (`mark`), or none: a glyph, its paint and its gap (`gap`),
    the spaces laid after the glyph, laid in place of
    `- ` before an unnumbered item under it, the item's rows hanging
    after the gap (5.3). A gap past one is how an application hangs
    rows at a column that nesting, two columns a level, can't reach,
    with no spaces in the text, so that a wrap keeps the hang;
  - *its descriptions' paint* (`described`), or none: the paint a node
    under it lays its description in, over its region's, in place of the
    tokens' own (5.3);
  - *an active name's paint* (`active_name`), or none: on an options item
    carrying this token, replaces the name's token paint over its region,
    beneath active and focus paint. None keeps the composed paint; the
    last of the item's tokens naming a replacement wins. It affects only
    the name, leaving descriptions, focus marks and bands unchanged (5.3);
  - *a focused value's paint* (`focused_value`), or none: on a text
    field or a text area carrying this token while it has the focus,
    laid over the node's own paint in place of the focus's paint on its
    value and its caret's cell, its placeholder taking the placeholder's
    paint over that; its focus mark, and its label where it lays one,
    keep the focus's paint. None lays the focus's paint over them all,
    as on any focused node; the last of the node's tokens naming one
    wins (5.4);
  - *spaced* (`spaced`): one blank row between each two children of the
    node that carries it, and of no node under it (5.3);
  - *pinned* (`pinned`): a node carrying it, laid in the body, may hold
    the body's first row while its own first row has scrolled above the
    window (5.2, *A pinned node*). A token with no look, or `false`, pins
    nothing.
  The nearest token whose look aligns `End`, or bands, decides it for
  the nodes under it.
- **The focus's paint,** laid last over the focused node's cells; the
  **placeholder's paint**, for a field's placeholder (5.4); the
  **active paint** (`active`), laid as a band across an options menu's
  active item, under the focus's paint (5.3).
- **The headings' paint** (`heading`), one for every level, laid on a
  heading and the nodes under it over their region's paint, under their
  tokens' looks; a border's title takes none (5.3, *a heading*).
- **Inline runs:** the theme may name a style token each for strong and
  emphasis, and for Markdown's other paints (`highlight.md`, 3). Only the token's paint is used: a run is part of a node,
  not a node of its own. No token or no look adds no paint.
- **Its glyphs,** `Glyphs`: the focus mark drawn before the focused
  node, and the mask drawn for each character of a secret's value.
- **Checked:** `Theme::valid` refuses two looks for one region or one
  token, a glyph that is not one cell wide (section 5) or is a
  control character, and a side region whose `percent` is not 1 to 99,
  whose arrangement is `Spread`, or whose border has sides or draws its
  title. The renderer takes only a valid theme.

## 4. The frame

- **A grid of cells,** `Frame`: its size, `Size { rows, columns }`, and a
  `Cell` per row and column, each a glyph and its paint. A glyph two
  cells wide takes its cell and the next, which holds U+0000 and is
  drawn as nothing. The frame also holds the cursor's position, when a
  field has the focus (5.4).
- **Bounded at its making:** `Frame::new(most)` holds at most `most`'s
  cells, which a u32 always counts (two u16 sides), and the renderer lays
  a window larger than that in its top-left `most` alone.
- **Its text,** `Frame::text`: each row as UTF-8, a line per row, a wide
  glyph written once, the row's trailing spaces removed.
- **Its print,** `Frame::print`, a frame as text with its paints, for a
  golden and a diff: the text; a line `--`; a line per row with one
  letter per cell naming its paint, `.` for the base, `a` to `z` and
  then `A` to `Z` for the others in the order they first appear, and
  `?` past those; a line `--`; a line per letter, `a: fore #RRGGBB back
  #RRGGBB bold dim italic underline reverse`, naming only what is set, a
  colour that is the terminal's default named by nothing (section 3);
  and the cursor, `cursor ROW COLUMN`, or `no cursor`.

## 5. How it lays out

`skein_ui_screen::render(tree, theme, size, focus, frame)`: from the
view's tree, a valid theme, the window's size and the shell's focus, the
frame. A pure function, step code under the subset, with no io and no
clock, writing into the frame it is given, its working storage bounded by
the tree's nodes and the frame's cells.

### 5.1 The text

- **A character's width,** `skein_ui_screen::width`: two cells for East
  Asian Wide and Fullwidth characters (Unicode's `EastAsianWidth.txt`),
  none for a combining mark and the other zero-width characters, which
  are not drawn (section 10), and one for every other.
- **Nothing from the tree drives the terminal,** as in the text shell
  (text.md, section 5): a control character and a byte that is not
  UTF-8 are laid as U+FFFD, a tab as a space; a newline starts a new
  line at the same indentation.
- **Wrapped at its room:** a line longer than its region's inner width
  breaks at its last space within it, else at the width, and goes on at
  the same indentation. A code block keeps each line's first columns,
  cut at the room instead of wrapped, so a wrap invents no code line.

### 5.2 The bands

- **Three bands,** top to bottom: the top regions, the body, the bottom
  regions. The top regions are laid from the first row down in preorder;
  the bottom regions from the last row up, the last in preorder lowest;
  the body takes the rows between.
- **Room in that order:** the bottom regions first, then the top, then
  the body, each cut at what is left; a region cut shows its first rows.
  A frame is never laid past its size.
- **A framed region** spans the frame's width: its border, then its
  padding, then its content at the inner width that leaves. A region
  whose border draws its title has its first level-1 heading in its top
  border, after the first corner and one glyph across, between spaces,
  and not again inside: `╭─ temper ───╮`. The heading's children whose
  token aligns `End` are drawn at the border's end instead, between
  spaces, before one glyph across and the last corner: `╭─ temper · Hello
  ──── 127.0.0.1:8367 ─╮`. Where the border lacks the room for both, the
  end's part is left out first, whole; then the title is cut at its end.
- **A region framed by rules,** its border with no sides: a row of the
  glyph across above it and one below it, across the frame's width, in
  the border's paint; no corners and no glyph down, so its content takes
  the frame's width less its padding. A title it draws is laid in its
  top rule after one glyph across, as a box's is, and its end's part
  before two glyphs across, where a box has one and its last corner:
  `──── Hello / Ask T2 on box ──`.
- **A title with no start:** a heading whose children all align `End`
  lays nothing at the border's start but its glyphs across, and its
  end's part needs the room for it alone, as one with a start does: its
  width and six more columns, within the border's inner span.
- **The body** is every node that is not in a placed region, in preorder,
  laid as lines at the frame's width. It scrolls: `Focus::scroll` is its
  first row shown. The renderer keeps the focused node's lines in view,
  moving the scroll the least it must, and never past the body's last
  row; the frame says the scroll it used, which the shell keeps, and
  `Focus::rows` the body's rows it laid, which the key reader pages by
  (`keys.md`, 2).
- **The body follows a log's end** (tree.md, 1.2, *an end request*): a log
  in the body whose end request is newer than `Focus::ended` sets
  `Focus::follow` and `Focus::ended` to it; while `follow` is set, the
  body shows its last rows, whatever it grows by between frames, unless
  a log in the body continues, which no shell follows, or the focused
  node is in the body and out of the rows that shows, which wins as
  above. A frame whose scroll is the body's last row, its body taller
  than its room, sets it too, so that paging down to the end follows it
  again; paging up clears it (`keys.md`, 2). With no log, `follow` set by the
  application does the same.
- **A place read back** is kept by its item: while `follow` is clear,
  the frame notes the keyed item (tree.md, 1.4) whose lines hold the
  body's first row shown, and that row's offset in its lines. The next
  frame finds the item by its key and sets `Focus::scroll` so that the
  same offset of it is the first row shown, whatever was added, grown,
  shrunk or taken away above it, within the body's last row and keeping
  the focused node in view as above; where the item is gone, or none
  was keyed, the scroll stays as it was. A frame of the same tree lays
  the same rows; while `follow` is set the end is kept, as above.
- **A pinned node:** of the body's nodes whose token's look is
  `pinned`, take the last in preorder whose first row lies at or above
  the row the body would show first without one. Where its first row
  is that row, it is in view and nothing pins, whatever lies above it;
  where its first row lies above, it holds the body's first row: its
  mark and the mark's gap, where its look has a mark, then its first
  line, the text before its first line break laid unwrapped and cut at
  the body's width with "…" (U+2026) in its last cell where longer, in
  the node's paint, banded across the body's width where its look
  bands. The body's other rows show its lines from the row under it,
  one fewer: while the body follows its end, its last rows; otherwise
  from `Focus::scroll`. A pinned node whose first row is in view pins
  nothing, and neither does one in a placed region or a side region.
  `Focus::scroll` stays the body's first row shown under the pinned
  row, and `Focus::rows` the body's rows from the bands alone, the
  pinned row among them, so that the bands alone still determine them.
  With a side region, the pinned row lies in the body's columns alone,
  and the side region keeps every one of its rows.

  Decided where the body would start without it, the pinned row never
  makes itself go: a frame lays it or not once, with no second pass.
- **A side region,** a region placed `Side { percent }`, is laid beside
  the body, at its end, on the body's rows: its width is `percent` of
  the frame's columns, rounded down, and the body is laid at the columns
  left before it, where it wraps, follows and scrolls as above. Its
  border, which has no sides and draws no title (3), is its glyph down in
  its first column on each of the body's rows, in the border's paint;
  then its padding; then its content, laid as lines at the inner width
  that leaves, from the body's first row, and cut at the body's rows.
  Its nodes are no part of the body's scroll, its following or the
  focus kept in view; a focused node in it takes the focus's paint
  where it lies.
  - *Its scroll,* `Focus::side_scroll`, is its content's first row
    shown, which the other window's keys page (`keys.md`, 2) while the
    focus stays where it is: the frame shows its content from that row,
    never past the row that puts its last row on the body's last, and
    says the scroll it used, which the shell keeps; `Focus::side_rows`
    is the rows it laid, the body's. It neither follows an end nor
    keeps the focus in view, and its place is a row: content added,
    grown or shrunk after that row leaves the rows shown as they were,
    within its last row.
  - *It opens at its head:* a frame that lays no side region, none in
    the tree or no room for one, sets `side_scroll` and `side_rows` to
    0, so that one laid again shows its first rows. With no side region
  in the tree the body takes the frame's width; with two, the first in
  preorder is laid and the others are not. The top and bottom regions
  keep the frame's width. Illustrative, `Side { percent: 50 }` with a
  border's `│` and a padding of 1, at 60 columns:

  ```
  ❯ What should it hold?        │ away-mode.md
                                │
  ✦ Two parts: the switch and   │ Who it reaches  new
    what it tells you.          │ A person's needs wait
                                │ while they are away.
  ```

### 5.3 The roles

- **Each node by its role, as the text shell prints it** (text.md,
  section 5): the same words, marks, indentation, states and properties,
  with these differences:
  - *no numbers:* where the text shell prints `[n] `, nothing, and a
    node it numbers `[-]` is laid with its `(disabled)` state alone;
  - *no first line:* the text shell's `== TITLE == STATUS` is not laid;
    a heading is laid where it stands, unless a border draws it;
  - *a heading* is laid as its text alone, without the text shell's `#`s
    and their space, in the theme's heading paint (section 3), which
    sets it apart as a text print can't, so the text shell keeps its
    marks; one a border draws as its title is laid as 5.2 says, in its
    tokens' paint alone;
  - *the focus mark:* each node a person acts on (the roles the text
    shell numbers, text.md, section 6) keeps two columns before it,
    which hold the theme's focus mark and a space while it has the focus,
    so the focus moving shifts no text;
  - *a status* is laid as its text, without the text shell's `* `: its
    region and its paint set it apart;
  - *paints:* each cell takes the base, its region's paint, its tokens'
    looks, then its run's paint (section 3) on that run alone, and the
    focus's paint last while its node has the focus. Plain and link runs
    add no paint; a code run adds none and keeps its backticks, but as
    `highlight.md`, 3 says;
  - *a log:* its entries are laid whole, oldest first, without the text
    shell's `(up, down: more lines)` command hint, and followed as 5.2
    says; reporting an edge in view is deferred to section 10;
  - *an options menu* (tree.md, 1.2, *options*), while its field is in the
    tree: one row an item, its focus columns, its name padded with spaces
    to the longest name among the menu's items and three more, then the
    first line of its description, cut at the row's end; each part in its
    own nodes' paints. Its name says no `(selected)`: the active item is
    shown, not said; nor `(disabled)`: a disabled item keeps its row and
    its place, in its own nodes' paints, and is never active (5.4) nor
    reached by the keys (`keys.md`, 2), so that a menu keeps its rows still while
    its consumer puts items out of reach, showing them by their paint.
    The active item (5.4) has the focus mark in its
    focus columns, the focus's paint over its cells, and the theme's
    active paint across the menu's inner width beneath them, as a band;
    the others' focus columns are blank. A menu with no field before it
    is laid as any menu. A token's `active_name` replaces only the active
    name's token paint as `screen.md`, section 3 specifies;
  - *a code block:* its lines are indented four spaces, or laid as
    `highlight.md`, 3 says, and cut rather than wrapped (5.1);
  - *a table:* its rows' cells in columns the rows share, ruled, as 5.5
    lays them, in place of the text shell's cells joined by ` | `.
- **A spread region** lays each child's first line on one row, the first
  child from the row's start and the others from its end, two spaces
  between them, each child's paint its own; what does not fit is cut from
  the first child's end. It takes one row, whatever its children, and
  keeps no focus columns: a focused node there takes the focus's paint
  alone.
- **Aligned to the end:** a node whose token aligns `End` lays each of
  its lines with as many spaces before it as its room leaves after it,
  its room the region's inner width less its indentation. A line as wide
  as its room is laid as any line.
- **A band:** a node whose token bands paints every cell of each row its
  lines take, from its region's inner start to its inner end, with its
  paint, before its text is laid on them; its indentation and a short
  line's end are painted with it.
- **A mark:** an unnumbered item under a token whose look gives a mark is
  laid with the mark's glyph and its gap, that many spaces, where the
  text shell writes `- `, the glyph in the mark's paint over the item's;
  its leading text follows on the mark's row, and its later lines, its
  blocks and every wrap of them hang after the gap, under its words: at
  the same indentation as under `- ` for a gap of one, a column further
  for each more. So a mark with a gap of two stands its item's every row
  three columns in from the mark's own. A numbered item keeps its
  number, and an item with no mark hangs as under `- `.
- **A description's paint:** a node under a token whose look gives a
  `described` paint lays its description in that paint over its
  region's, in place of its tokens' paints, so that a name and its words
  differ (an options menu's command and what it does).
- **Spaced:** the children of a node whose own token is `spaced` are laid
  with one blank row between each two, in the region's paint, never
  before the first or after the last; a child laid as no row takes no
  gap.
- **Not laid:** what the text shell does not print (text.md, section
  5), but the placeholder, which the full-screen shell draws (5.4); a
  shortcut is the node's own words' to say.

### 5.4 Fields and the focus

- **The focus,** `Focus`: the focused node's id or none, the caret's
  byte offset in its value, the body's scroll and the last focus request
  honoured; an options menu's active item or none; whether the body
  follows its end, and the last log end request honoured (5.2); the
  body's rows in the last frame laid; and a side region's scroll and
  rows (5.2, *A side region*). The shell keeps it; the renderer and the
  key reader change it. It starts with none of them: no focus, nothing
  active, not following, no request honoured, no rows, a side region at
  its first row.
- **The active item** of an options menu (tree.md, 1.2): the shell's, while
  the focus is in the field the menu follows. The renderer keeps it on
  one of the menu's enabled items: one gone, disabled, or none, and it is
  the item marked selected, or else the first; the field losing the
  focus, or the menu leaving the tree, leaves it none.
- **A focus request** (tree.md, 1.2) newer than the last honoured moves
  the focus to its node, the caret at its value's end. A focused node
  gone from the tree, or no longer one a person acts on, leaves the
  focus none.
- **A text field** takes one row: `NAME: ` and its value from the offset
  that keeps the caret in view, or, where its token's look says no
  label, its value alone after its focus columns, its name still the
  tree's; an empty value shows its placeholder in
  the placeholder's paint, if it has one. Focused, its mark and its
  value are in the focus's paint, or its value and its caret's cell in
  its token's focused value's paint where the look names one (section
  3). A secret's value is the
  theme's mask, once per character, and never its bytes. A text area
  wraps its value as lines (5.1).
- **The cursor** is shown at the caret while a field or a text area has
  the focus, and hidden otherwise.

### 5.5 Tables

A table's rows share its columns, each as wide as its widest cell, so
that a table reads as one: a person reading a terminal's text sees its
columns line up, as a browser shows them. The text shell keeps its
cells joined by ` | ` (text.md, section 5); this layout is the
full-screen shell's alone.

- **Its columns:** the n-th cell of each row, a column header, a row
  header or a data cell alike, stands in the n-th column. The table has
  as many columns as its row with the most cells, and a row with fewer
  leaves the rest of its columns blank.
- **A cell's width:** the columns its text takes laid on one line, as
  its row lays it: its runs, a code run with its backticks (5.3), a
  column header's sort; and after a row's last cell, within that cell,
  the row's own states and its position (text.md, section 5), so that
  they count in that column. A newline in a cell's text starts a new
  line of the cell (5.1), and the cell is as wide as its widest line.
- **As wide as its widest cell:** each column takes the width of its
  widest cell, and the table the sum of its columns' widths and three
  columns between each two. Its room is its region's inner width less
  its indentation, as an aligned line's is (5.3). A table that fits its
  room is laid at those widths, and none is widened.
- **Narrowed a column at a time:** while the table is wider than its
  room, its widest column gives one column, the first of them in the
  row's order where several are widest, until the table fits, or until
  no column is wider than two cells, so that a wide glyph always fits
  its column. A table still wider than its room is cut at the room's
  end, line by line, as a code block's line is (5.1).
- **Wrapped in its column:** each cell is laid at its column's width
  and wrapped there as a line is at its room (5.1): at its last space
  within the column, else at its width, its later lines from the
  column's start. A row takes as many lines as its tallest cell, each
  cell from the row's first line down, and each cell's lines are padded
  with spaces to its column's width.
- **Its rules:** ` │ ` between each two columns, on every line of a row;
  and under every row the table lays but its last, the head's among
  them, a rule: `─` across each column's width, and `─┼─` where ` │ `
  stands between two columns. There is no rule above the first row or
  below the last, no glyph at the table's sides and no box around it.
  Both are faint: ` │ ` takes its row's paint and a rule the table's,
  with dim laid over it (`Paint::over`, section 3).
- **The head bold:** a column header's text, its sort with it, is laid
  with bold over its own paint. A row header is laid as a data cell is.
- **Where it stands:** every line of a table, its rows' and its rules',
  starts at the table's indentation, as any block's lines do, so that
  under an item's mark a table stands two columns in, as the item's
  other blocks do (5.3, *A mark*). A row that lays no line, an
  all-empty header row (text.md, section 5), takes no rule. A child of
  the table that is no row is laid where it stands, as any node is. The
  table's description is laid before its rows, and a row's and its
  cells' descriptions after the row's lines and before the rule under
  it, as the text shell orders them (text.md, section 5).
- **Bounded:** the columns' widths, at most one for each of the table's
  cells, are the renderer's working storage, within its bound by the
  tree's nodes (section 5).

Illustrative, a table two columns in, its room 58 columns: its title's
column, 48 columns at its widest cell, gives 8, and its cells wrap in
it.

```
  Goal  │ Title                                    │ State
  ──────┼──────────────────────────────────────────┼────────
  19176 │ jig's core children become private to    │ Running
        │ the engine                               │
  ──────┼──────────────────────────────────────────┼────────
  19177 │ The core's continuations become one      │ Waiting
        │ typed reply                              │
```

## 6. Keys

Moved to [`keys.md`](keys.md).

## 7. Drawing

`skein_ui_screen_terminal::draw(last, next, depth, out)`: the bytes that
take the screen from the last frame drawn, or from nothing, to the next.
Step code, writing into the list it is given.

- **Only what changed:** each run of cells that differs from the last
  frame's is moved to and written, with the paints that change before
  it; with no last frame, or one of another size, the screen is cleared
  and every cell written.
- **Colours** as 24-bit `SGR 38;2` and `48;2` at depth `True`, and as the
  nearest of the 256 indexed colours, the 6×6×6 cube and the gray ramp,
  at depth `Indexed`; a colour that is none is the terminal's default,
  SGR 39 for the text and 49 for the background, which the reset (`ESC [
  0 m`) that begins each change of paint already sets, so nothing more
  is written for it.
- **The cursor** last: moved to the frame's cursor and shown, or hidden.
- **Bounded:** at most the bytes of a whole frame of `most`'s cells, each
  with its paint changed, which `skein_ui_screen_terminal::draw_bound`
  gives.

## 8. The terminal

Moved to [`terminal.md`](terminal.md), section 1.

## 9. Its tests

- **Golden frames** fix the renderer: frames' prints (section 4) kept as
  files beside the crate's step tests (`src/tests/golden/`) and changed
  only by hand, built from fixture trees through skein-ui's builder and a
  fixture theme, with no application's view:
  - a tree with every role, every state and every property, as the text
    shell's golden has it (text.md, section 8), at 80 by 24, and at
    80 by 144 to hold the whole tree;
  - regions placed at the top, framed with a title, and at the bottom,
    spread, around a body; the same in a frame too small for them;
  - wrapping, a wide glyph at a row's end, control characters and bytes
    that are not UTF-8;
  - a field focused with its caret, a secret masked, a value scrolled to
    its caret, a placeholder; the body scrolled to keep the focus; a
    field and a text area whose token names a focused value's paint,
    their marks alone in the focus's paint;
  - a region framed by rules; a title with a part at the border's end,
    in a frame wide enough for both and in one that cuts the title; a
    line aligned to its end; a band, indented and wrapped;
  - an options menu after a focused field, its names' column and its
    active item's band, an item disabled; the body following a log's end
    as it grows, and staying where the person scrolled up;
  - a side region beside a body that follows its log's end, its border's
    glyph down on each of the body's rows, its content cut at them, and
    the top and bottom regions across the frame's width; the same body
    with no side region in the tree; a side region taller than the
    body's rows at a scroll, at one past its last row shown at its last
    rows, and at its first rows again after a frame with none;
  - a table (5.5) whose columns take their widest cells' widths; the
    same table narrowed a column at a time at a smaller room, its cells
    wrapped in their columns; its rules faint and its head bold in the
    print's paints; a row with fewer cells than its head and one with
    more; and a table at a room too narrow for its columns, each at two
    cells and its lines cut at the room's end;
  - a heading of each level with no marks, in the heading paint under a
    child's token; a border's title without it; strong and emphasis in
    their own paints among other runs on the same node;
  - `Theme::valid`'s refusals.
- **The keys:** the decoder's table, each sequence whole and split at
  every byte; the key reader's table, each key on each kind of focus,
  with a disabled node, a shortcut while a field has the focus, Escape in
  a dialog and in a form, a value at its bound, the keys of a field an
  options menu follows, and paging by the body's rows with `follow`
  cleared and set; the other window's keys paging the side region by
  its rows, the body's scroll and the focus left as they were, and
  doing nothing with no side region laid.
- **The drawing:** a first frame whole, one cell changed, a resize whole,
  the cursor shown and hidden, the indexed depth's nearest colours, a
  cell whose paint names no colour drawn in the terminal's defaults
  after a coloured one, and `draw_bound` for a frame at `most` with every
  paint changing.
- **The answers:** the decoder's rows for the background's answer with
  BEL and with `ESC \`, 1 to 4 digits a component, either case, split at
  every byte; another `11` answer unreadable; another OSC dropped; one
  past 64 bytes dropped whole, its next key kept; `ESC ]` as `Alt` before
  `answers`; no answer ever a key.
- **The terminal** on skein's simulated machine, in `tests/ui-screen`
  (../testing/layout.md, section 1): `ENTER` first; keys split across reads; frames
  paced, one at a time, the newest drawn; a frame larger than the output's
  room in pieces; a resize asking the window and drawing whole; `LEAVE`
  last on each way out, closing, the input's end and a close while a
  frame is being written; nothing after it; `ASK_BACKGROUND` right after
  `ENTER` where a wait is given and never otherwise, the background
  answered, unanswered once the wait has passed, and unanswered at the
  input's end.
- **The panic's way out:** skein-fail-stop's fixture sets a restoration
  that writes a mark, panics, and its test finds the mark before the
  report (`tests/fail-stop`).
- **An application's full-screen client** is tested in its own tiers: its
  worlds play this shell's renderer and key reader through its host,
  never a terminal.

## 10. Later

- **Grapheme clusters:** a combining mark joined to the cell before it,
  and an emoji sequence as one glyph, in place of marks not drawn.
- **A log's edge near** (README.md, section 6): the renderer measures which
  bound log's edge is in view and the shell reports `Near`; until those
  reports exist, a log is laid whole and the body shows the rows its
  scroll selects (5.2).
- **A text area's rows:** `Up` and `Down` moving the caret by rows in a
  text area, in place of the focus.
- **The pointer:** a mouse's press on a node and its wheel on the body.
- **A side region's place kept by its item:** a side region's scroll is
  a row (5.2, *A side region*), so content grown above that row moves
  what it shows; keeping its place by a keyed item, as the body's is
  (5.2, *A place read back*), is later, until an application's side
  region grows above the place read by more than a row or two.
- **Right-to-left text,** with the text shell's (text.md, section 9).

## 11. Open questions

- **Apple's primary modifier:** a terminal gives no Command key, so the
  primary modifier is Control on every platform here (README.md, 6.1 names
  Command on Apple's). Whether a shortcut with the primary modifier
  should answer to Control on macOS waits for an application that names
  one.
- **The shell's own words:** its states and entry kinds are the text
  shell's English words (text.md, section 9).
