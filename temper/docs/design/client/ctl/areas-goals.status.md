# areas-goals: status

2026-12-03. Where the tree's code lags or departs from [areas-goals.md](areas-goals.md).

- **Not yet:** area 2: `work start`, its title's warning and its `--as-allowed` line, in place of `goal start` [in flight: change 31931]
- **Not yet:** area 2: `goal start`'s and `milestone new`'s `--budget` in ctl's amount, and `--as-allowed`'s help lines saying what it takes [in flight: change 7671].
- **Not yet:** area 2: a budget or tasks raised by `task amend` is not
  funded by the party who gives it: the engine resizes the task's
  existing funder's reservation, whoever amends, as jig's
  `jig/docs/design/domain/authority-budgets.md`, 1 ("Whoever widens a task
  funds it") records as not yet built. The admission ctl compares
  against is the giver's, so a raise within the giver's bounds is sent
  and charged to the existing funder.
- **Not yet:** the whole document: area 2 cannot distinguish a refused creating offer's
  capacity cause from its role cause: jig's `me` carries absence alone
  (`jig/docs/design/client/domain/contract/documents.md`, 3). Its diagnostic names
  the role and `documents.lines` as checks, without asserting either cause.
