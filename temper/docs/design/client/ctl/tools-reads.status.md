# tools-reads: status

2026-12-07. Where the tree's code lags or departs from [tools-reads.md](tools-reads.md).





- **Not yet:** 1: `temper ctl status` and its help page `ctl-status` remain, printing the restart lines; with the restart read gone it has nothing to read (`../../domain/landing-settings.md`, 1.1, *No restart is said for a landing*) [in flight: change 38602].
- **Not yet:** 1: `settings show project-landing` and `project-gates` print a file waiting for the next start, or removed with its settings taking over then, and not one this start's limits refused [in flight: change 38602].

- **Not yet:** 1: `settings show charter NUMBER --project PROJECT` heads the
  charter's text with its number and name, but does not say whether the text
  is the stock's or was set whole, when no project charter binds it, its number
  is in the stock's range, and its newest setting has no overlay. At a later
  revision the setting read's document names no origin for that case, so the
  preview cannot tell the stock's text from a whole replacement.

- **Not yet:** 1: `role list` and `role show`; 3: `role start` (`../../domain/agent/standing.md`, section 6).

- **Not yet:** 1: `landing times` [in flight: change 2671].

- **Not yet:** 1: `project show` of a deleted project prints `unknown` or `gone`, never `project 3 was deleted` [in flight: change 634].

- **Not yet:**  the groups `qa` and
  `deployment`, absent from `temper-client-tools`' `table.rs` `GROUPS`.
  1: `repository receipts`, `qa marks`,
  `qa passes` and `hold list`.  `task move
  --under`, `task succeed --by`, `qa choose`, `task hold` and `project hold`.
   the missing area operations remain `areas.status.md` (Not yet, the whole document).
   the hello stop-bound units remain `results.status.md`, 1.
   the trailing-help command syntax remains `command-line.status.md`, 1.1.
  the missing joined ctl stories remain `testing.status.md`, 2.
  the real-loop connected-forge stories remain `testing.status.md`, 3.
- **Departs:**  `project` is area 1's (`jig/rows.rs`
  `PROJECT_SHOW`, `PROJECT_FUND`, `PROJECT_MAKE`), not area 3's; the placeholders add
  `HOST:PORT` and `URL`. 1: `settings show template|policy` takes
  `--revision` too; `landing show` takes `TASK [--project PROJECT]`, not
  `LANDING`; `landing list` takes no `--newer-than` or `--after`, and
  its `--ended` adds the ended to the live.  `task stop` places a
  hold over the task's subtree (`jig/rows.rs` `STOP`), as jig's `Stop`
  does (jig's `domain/people/acts.md`, 1), where its row holds the task;
  `hold lift` is keyed optionally (`Keyed::Optional`).  the question-number omission remains `results.status.md`, 1. the budget-print scaling remains `results.status.md`, 1. the pinned-account wait contradiction remains `results.status.md`, 1. the person-task amendment's missing arguments remain `results.status.md`, 1.  the authority-entry bound remains `bounds.status.md`, 1.
