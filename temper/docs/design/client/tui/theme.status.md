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
- **Not yet:** 1: no code, keyword or string colour; 2, *Its tokens*: no
  `tui-code`, `tui-code-block`, `tui-keyword`, `tui-string`,
  `tui-comment`, `tui-added`, `tui-removed`, `tui-link` or `tui-quote`,
  and `tui-bullets`'s mark has no paint [in flight: change 34114].
- **Not yet:** 2, *Inline Markdown*: the theme names no token for inline
  code, a code block, a class, a link or a quote, and `tui-code-block`
  has no mark [in flight: change 34116].
