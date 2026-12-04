# ui-screen: status

2026-12-04. Where skein's code lags or departs from [screen.md](screen.md).

- **Not yet:** 6.1: a paste past the settings' most bytes is dropped whole
  and is `PasteTooLong`; the decoder still keeps its first bytes and drops
  the rest. [in flight: change 33155]
- **Departs:** 6.2: the terminal keeps Left and Right for caret movement, not
  shortcuts, and Escape treats a form that folds away like any other form.
  The pager shortcuts and the fallback to a folding form in `README.md`, 6.1
  are for the web shell.
