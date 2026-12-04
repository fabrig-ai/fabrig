# ui-screen: status

2026-12-04. Where skein's code lags or departs from [screen.md](screen.md).

- **Not yet:** 3, 5.3 and 9: strong and emphasis runs use the node's paint
  alone, including in the golden frame [in flight: change 32881].
- **Departs:** 6.2: the terminal keeps Left and Right for caret movement, not
  shortcuts, and Escape treats a form that folds away like any other form.
  The pager shortcuts and the fallback to a folding form in `README.md`, 6.1
  are for the web shell.
