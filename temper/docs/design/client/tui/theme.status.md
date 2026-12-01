# theme: status

2026-12-01. Where the tree's code lags or departs from [theme.md](theme.md).

- **Not yet:** *Its tokens*: no `tui-run-off`; `tui-name` is not drawn
  on an ended run's counts, nor `tui-faint` on the "└" before a run's
  call under way [in flight: change 29263].
- **Not yet:** *Its tokens*: no shown call, so `tui-name` on its tool,
  `tui-faint` on its result's "└" and `tui-run-failed` on a failed
  one's result are not drawn [in flight: change 29265].

- **Not yet:** *Its regions* and *Its tokens*: no `tui-header`, and no
  `tui-mark-cyan`, `tui-mark-blue` or `tui-mark-violet` [in flight:
  change 3431].
- **Not yet:** *Its tokens*: no `tui-why`, and `tui-spaced` draws no blank row under the launchpad's header; a need's " · asked AGO" is not drawn [in flight: change 784].
- **Not yet:** *Its tokens*: `tui-faint` and `tui-hint` are not drawn
  on a delegated task's " · " and state on its card in a chat [in
  flight: change 8714].
