# theme: status

2026-12-04. Where the tree's code lags or departs from [theme.md](theme.md).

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
- **Not yet:** *Its regions* and *Its tokens*: `tui-working` holds the
  working row on every chat and talk, `tui-running` carries the mark
  `✦`, and `tui-signal` carries none of the working row's [in flight:
  change 33864].
- **Not yet:** *Its tokens*: `tui-hint` carries the working row's
  "Worked for TIME", and no turn's time in the conversation [in flight:
  change 33865].
