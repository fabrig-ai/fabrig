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
- **Choosing ways** (`../pages/settings-workflow.md`, 1): the How work
  runs tab's column (`temper-how-wide`) is at most 1020 px; Repositories
  keeps the shared Settings width and the phone keeps its width. At every
  width the ways tabs form a wrapping row with 4 px gaps, 10 px above the
  full-width pane. Each tab has 6 px 14 px padding. Headlines are 15 px
  at weight 600, on one line with an ellipsis where they don't fit; the
  whole headline is on hover and in the tab's accessible name. The selected
  tab and pane take `--gf-hover`. The pane's corners are 8 px and padding
  18 px 24 px 14 px, leaving at most 972 px inside. Its line is at
  14 px on 1.55, in two line-heights and at most 560 px, and ends in an
  ellipsis at the second line where the pane is too narrow for it; the
  whole line is on hover and in its accessible name. If the small
  underlined acts do not fit beside it they go beneath. Change, Remove
  and Add show their name once. A removed row has a faint pill; its
  pane's content fades to .35, with Put back remaining usable. The gallery is two
  columns, one on a phone; names mono 13.5 px at weight 500, lines 13 px
  muted. The foot has a hairline and wraps as its available width asks.
- **The ways rail** is 720 px wide by 186 px high, or 196 px high when
  any way drawn uses the lower stop-word line. The height is shared across
  ways so changing the selection doesn't move the page. Stops before the
  final bar stand evenly from x 12 to 610, judgement at y 54 and mechanics
  at 150. Code runs level on the base, and the road curves
  up to each judgement; above the line the road is `--gf-signal` at .42,
  below `--gf-faint`. A person's ring has radius 8 in `--gf-signal`;
  a model's star spans 22 px in the same colour, three small ones for
  `ProduceMany`; a needed star is hollow. Code is a rounded 12 px ink
  square. An intermediate branch is a thin upright with its words below;
  the final bar is at 714 with its branch's name above. Stop words are
  mono 11.5 px, measured at 7 px a byte, with at least 6 px between words
  sharing a row. A label that would crowd the preceding words on its row
  takes the other line: y 21 instead of 35 above judgement, or y 187 instead
  of 174 below mechanics, clearing any over-words there. The next stop on
  the row compares with the words that stayed there. A way whose stop
  words still crowd on the other line draws no rail: its figure shows
  the readable list of its stops instead, each opening its card, with the
  key below, and its words are never cut or overlapped (Free Ekanayaka,
  2026-12-05). Such a way draws nothing, so it takes no part in the shared
  height or the margin words' places.

  The margin words align to the right at x 714, like the final branch's
  name. "judgement" is signal at y 35, or 58 if it can't clear every way's
  words there. "authority" is muted at y 105, on the dotted line, which
  ends 10 px before the word begins. "mechanics" is muted at y 174, or left
  out if it can't clear the code words on that row in every way drawn; it
  never moves up to the road. A gathering's band is ink at .035, rounded
  8 px, labelled "RECIPE ×n · at once" at its top.
  The key is mono 11.5 px below the rail: model, person, code, only when
  needed, with their marks. "Point at a stop to see who does what there."
  at its right. On a phone the rail and key are omitted. A lit, open or
  focused stop's words use the bundled IBM Plex Mono 600 face, not
  synthetic bold.
- **The run** (`../pages/chat/conversation.md`, 3) has a trail behind the
  leading dot. A moving dot is radius 6, ink under the line and signal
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
