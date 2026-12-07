# Settings and accounts' look

Settings and accounts' look is split from [the browser's look](look.md).

## 1. Settings and accounts

- **Settings' look** is the greenfield mock's `settings.html`, its
  `mock.css` rules taken exactly, values and all (`.col`, `.intro`, `.kicker`,
  `.headline`, `.lede`, `.tabs`, `.settings`, `.setting`, `.checks`, `.switch`,
  `.toggle-row`, `.section`, `.section-head`, `.lines`, `.when`, `.band`,
  `.quiet-band`, `.facts`, `.btn.small`, and their rules at 760 px and under),
  in `temper.css`, scoped under the project's frame with its `--gf-*` variables,
  as Home's are, on tokens of its own, `temper-settings*`. A disabled select is
  faint on no fill. Every select under Settings draws `files/chevron.svg` 14 px
  in from its border, with 36 px of padding at its right, by one rule no other
  scope in the stylesheet outweighs. A proposal of settings' card takes the conversation's
  `.proposal`, with `.proposal.superseded` at `opacity: .5` and `.proposal-state.ok`.
  The mock's `.proposal-split` is the review page's (`../pages/settings.md`, 2).
  `Forges` and `Accounts` take the same values on their rows (`../pages/README.md`,
  *The rows*): `.lines`' hairline and padding on a `details`, the chevron of
  `.switcher > summary::after` and, opened, `.setting`, `.btn` and its kinds and
  `.text`. A control a row shares with `ConnectForge` or the welcome takes them
  by a rule scoped under the row, so those pages keep their look. `Builders`
  adds `.empty`, and `Adopt` takes the `.col`, `.text` and `.btn`. No rule
  under the `--temper-*` tokens reaches these pages: the old rows' and pages'
  rules go, rather than being overridden. A flow's path takes `Ask`'s
  crumbs' values, its "‹" alone at 760 px and under.
- **Choosing ways** (`../pages/settings-workflow.md`, 1): the column is
  at most 1020 px. The wrapping segmented switch has a sunk `--gf-hover`
  track, 3 px padding and 2 px gaps. Its 14.5 px tabs keep their full
  accessible names. The selected tab is raised on `--gf-surface` with a
  soft shadow, or on `#3b3b37` at night. The pane has no ground, radius
  or side padding. The line is 15 px on 1.6, up to 560 px and two lines,
  with the whole line on hover.
- **Examples** sits beside Your own at 900 px of column width, otherwise
  stacks and caps at 560 px. Below 420 px of card width its decorative
  sketch hides. The modal is at most 1040 px wide and snaps horizontally
  one slide at a time; it also has arrows, dots and arrow keys. On a
  phone it is a bottom sheet with the readable stop lists, not SVG rails.
- **The ways rail** draws in a 972 × 186 px scene scaled to its figure.
  At x 966 the right-aligned margin words are "judgement" in signal at
  y 35, and "authority" and "mechanics" in muted ink at y 105 and 174.
  The dotted authority line ends 10 px before its word.

  Stop words are mono 11.5 px, measured at 7 px a byte, on one line per
  row: y 35 for people and agents, y 174 for code and intermediate
  branches. The labels on these rows are centred on their stops. The
  first stop is at the greater of 12 and half its label width rounded up. Place stops left to right with each gap at least
  64 px between two top stops or 48 px otherwise, at least enough for
  18 px clearance from the previous words on the same row, and at least
  an even share. Use the largest share that keeps each row's last words
  18 px clear of its margin word and leaves room for the gathering band
  where present. If the stops cannot fit, show the readable list instead,
  each stop opening its card, with the key below. Over-words stay in the
  stop data, cards and run topology but are not drawn on the rail. A lit,
  open or focused stop's words use the bundled IBM Plex Mono 600 face.

  The road reaches the top at y 54 and runs level on the base at y 150.
  Each climb or descent is a cubic over 46 px, with the rest of the gap
  level on the base. Between two top stops less than 92 px apart, split
  the gap in half for the descent and climb. Above authority the road is
  `--gf-signal` at .42, below `--gf-faint`. A person is a signal ring of
  radius 8, a model a signal star of radius 11. For `ProduceMany` draw
  three stars of radius 8, at x − 17 and x + 17, then x; a needed star
  is hollow. Code is a rounded 12 px ink square. An intermediate branch
  keeps its thin upright. The final bar at x 966 is 3 × 20 px, centred on
  the base, with its branch name right-aligned there at y 132.

  A gathering's band is solid `--gf-hover`, rounded 8 px, from y 1 to
  185. Hollow marks use the ground beneath them. Hover keeps the arrow
  and opens the bold stop's card without a box. A focused stop has a
  2 px `--gf-composer-focus-line` ring.
  Its left edge is halfway between the preceding label's end and the
  band's first label's start, but at least 16 px before the first stop
  (at the scene edge if there is no preceding stop). Its right edge is
  12 px after its last label and at least 16 px past that stop, leaving
  at least 10 px before the margin words. Centre "RECIPE ×n · at once"
  in the band at y 15.

  The key is mono 11.5 px below the rail: model, person, code, only when
  needed, with their marks. "Point at a stop to see who does what there."
  is at its right. On a phone the rail and key are omitted. A way's view
  in a chat's reply or document (`../pages/chat/conversation.md`, 3) draws
  the same rail and key, scaled to its column as to How work runs'
  figure; on a phone it shows the rail's readable stop list alone, each
  stop opening its card, where How work runs omits the rail.
- **The run** (`../pages/chat/conversation.md`, 3) follows the drawn road
  and stop positions, with a trail behind the leading dot. A moving dot
  is radius 6, ink under the line and signal
  above it, travelling at 0.34 px/ms and easing in and out between stops.
  In a hold the dot is hidden and the lit mark grows to 1.4 with
  `transition: transform .25s`, without a glow. Hold
  a code stop 900 ms, a person or model 1500 ms, and the end 1800 ms.
  Parted dots vary their pace within ×0.7–1.35 and their holds within
  ×0.45–1.8. No motion draws offscreen or on a hidden pane; reduced
  motion shows the trail whole with no moving dot.
- **The ways rail card** floats 340 px wide under the stop, above it
  near the viewport's foot, and stays within the viewport. It has the
  capitalised stop heading at weight 600, the `who` at 12.5 px muted,
  then the card's line and its facts as terms. It never moves the rail.
- **An account's row** (`../pages/accounts-words.md`, 1) is the look request
  `accounts-usage`'s (2026-11-18), its overlay's rules in `temper.css`
  under Settings' rows, the rules they replace removed:
  - *Usage:* the head's `temper-usage` group, 10 px under the line, its
    windows 4 px apart; each `temper-usage-window` a grid of its name
    (`temper-usage-name`), 48 px at every width, so that a model's name
    fits ("Sonnet", the widest today, 41 px; the look request
    `usage-model-week`), its bar, 120 px, its share
    (`temper-usage-used`), 36 px, right-aligned in ink, and its pace
    (`temper-usage-pace`), faint, 12 px apart, in 13 px on 1.6, muted, with
    tabular figures. The bar, `temper-usage-bar`, is skein's meter with its
    words hidden from sight: 4 px high, 2 px corners, `--gf-ink-2` to
    `--skein-ui-progress` on `--gf-line`; `--temper-amber` under
    `temper-usage-warned`, 80% or more; `--temper-red`, whole, under
    `temper-usage-limited`. "Full in", `temper-usage-fills`, is amber. At
    760 px and under, the grid is the name, the bar and the share, and the
    pace takes the row under the bar. The state is a token on the window,
    where the request's overlay reads a `data-state` no element of skein's
    carries.
  - *The check line and the uses:* `temper-account-check` and
    `temper-account-pays`, 13.5 px, muted.
  - *Quiet acts,* as `.proposal`'s and Remembered's secondary acts: every
    button and link in a row, the section head's "+ Connect a model" and
    "Sign out", no box and no border, 6 px corners, no fill, muted 13.5 px
    at weight 400, 32 px high on 5 px 10 px of padding; on hover the
    `--gf-hover` ground and ink; 44 px high at 760 px and under. A row's
    acts, `temper-account-acts`, are one wrapping line 10 px under its
    facts, 2 px apart, hung 10 px into the margin so that the first act's
    words align with the row's, as a source's first act is. "Remove
    account", `temper-account-remove`, is pushed to the line's end and red
    on hover. A move, `temper-account-move`, is 32 px wide, its arrow 15 px,
    "↑" for `temper-account-up` and "↓" for `temper-account-down`, drawn by
    the stylesheet over its name's words, which a named button shows and
    a reader reads. Forges' rows, sharing the rows' values, take the quiet
    acts too, by the overlay's selectors as they are.

## 2. Open questions

None.
