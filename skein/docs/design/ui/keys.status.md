# keys: status

2026-12-06. Where the tree's code lags or departs from [keys.md](keys.md).

- **Not yet:** 1: `ESC [ 5 ; 3 ~`, `ESC [ 6 ; 3 ~` and `ESC` with a
  control byte decode as no key, where they are `AltPageUp`,
  `AltPageDown` and `ControlAlt`; 2: no row for the other window's
  keys, and `alias` gives nothing for `ControlAlt` `v` [in flight:
  change 37391].
- **Departs:** 2: the terminal keeps Left and Right for caret movement, not
  shortcuts, and Escape treats a form that folds away like any other form.
  The pager shortcuts and the fallback to a folding form in `README.md`, 6.1
  are for the web shell.
