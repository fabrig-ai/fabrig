# ui-screen: status

2026-12-05. Where skein's code lags or departs from [screen.md](screen.md).

- **Not yet:** 3: `Theme::valid` refuses a mark whose gap is zero, and
  the theme names no token for Markdown's other paints; 5.3: a code
  block's body lays its backticks [in flight: change 34113].

- **Departs:** 6.2: the terminal keeps Left and Right for caret movement, not
  shortcuts, and Escape treats a form that folds away like any other form.
  The pager shortcuts and the fallback to a folding form in `README.md`, 6.1
  are for the web shell.
