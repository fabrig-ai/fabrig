# keys: status

2026-12-06. Where the tree's code lags or departs from [keys.md](keys.md).

- **Not yet:** 2: the row `Control` `v`; `Alt` `v`: `alias` gives
  neither as `PageDown` or `PageUp`, so Control `v` and Alt `v` look for
  a shortcut and page nothing [in flight: change 36882].
- **Departs:** 2: the terminal keeps Left and Right for caret movement, not
  shortcuts, and Escape treats a form that folds away like any other form.
  The pager shortcuts and the fallback to a folding form in `README.md`, 6.1
  are for the web shell.
