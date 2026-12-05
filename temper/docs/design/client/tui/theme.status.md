# theme: status

2026-12-05. Where the tree's code lags or departs from [theme.md](theme.md).

- **Design departs:** 2, *Its headings*: the user's request of
  2026-12-02 asked for a token of the TUI's own, `tui-heading`, bold,
  beside `tui-name`; the bold is the theme's heading paint instead
  (skein's `ui/screen.md`, 3), since a heading the screen lays carries
  no token of the TUI's: skein's Markdown reader tags none, and the
  screen tells a heading by its role, as it does a placeholder. It is
  still the TUI's own paint, apart from `tui-name`'s, as the request
  wants; the goal's designer's choice, 2026-12-02.

- **Not yet:** *Its regions* and *Its tokens*: no `tui-header`, and no
  `tui-mark-cyan`, `tui-mark-blue` or `tui-mark-violet` [in flight:
  change 3431].
- **Not yet:** *Its tokens*: no `tui-why`, and `tui-spaced` draws no blank row under the launchpad's header; a need's " · asked AGO" is not drawn [in flight: change 784].
- **Not yet:** *Its tokens*: `tui-faint` and `tui-hint` are not drawn
  on a delegated task's " · " and state on its card in a chat [in
  flight: change 8714].
- **Not yet:** 2, *Its tokens*: `tui-hint` is drawn on "Enter opens ·
  Esc back to the box", not on a row's keys [in flight: change 34519].
- **Not yet:** 2, *Its tokens*: `tui-field` is not drawn on a chat's
  name renamed on its launchpad row [in flight: change 34522].
- **Not yet:** 2, *Its tokens*: `tui-head` and `tui-hint` are not drawn
  on the keys screen [in flight: change 34524].
