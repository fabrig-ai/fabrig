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
- **Not yet:** 1 and 2, *The band*: where the terminal answered no
  background there is no band, no `theme::neutral_band`, and the
  person's words are dim after an accent "❯"; on the answered band
  their "❯" is dim, not accent and bold (`tui-said`), and a list's
  active item and the launchpad's picked row have no band without an
  answer [in flight: change 34985].
- **Not yet:** 2, *Its tokens*: `tui-said` does not pin [in flight:
  change 34992].
- **Not yet:** 2, *Its tokens*: `tui-hint` draws no " · Esc folds the
  pane", and `tui-faint` still draws " / " in the rule above the box
  [in flight: change 34991].
