# tools-acts: status

2026-12-05. Where the tree's code lags or departs from [tools-acts.md](tools-acts.md).

- **Not yet:** 1: `role talk TASK TEXT` prints every turn positioned after its words through the met delivery, not the turns from the first that read through them to short of the first that read through later words [in flight: change 34138].

- **Design departs:** 1, the `project role` row, from the request of
  2026-12-02 that an owner can take a person off a project's roster: it
  has `project role PROJECT PARTY none` refuse a removal that would
  leave the project with no owner "as jig decides". jig judges no owner
  count in a roster (jig's `domain/people/acts.md`, 2), and an owner may
  set one that leaves out every owner, so ctl refuses it itself, from
  the same read, before anything is sent, naming why. jig's rules are
  unchanged; giving the only owner another role is still sent as today.

- **Departs:** 1, the `task cancel` row: on a chat holding a copy, a
  same-key retry is replayed only from the kept request. A fresh rebuild
  after the close cannot reconstruct the move list, so it is refused
  instead of getting its first answer: jig compares the whole intent
  before replaying a key.

- **Not yet:** 1: `draft list`, `draft ready` and `draft not-ready`,
  absent from the table [in flight: change 665].

- **Not yet:** 1: the engine host's read of a settings file returns no
  notices: a successful read carries its typed call alone
  (`temper-engine-smith`'s settings read). Format 1 has no moves, so no
  notices arise.

- **Not yet:** 1: `project delete PROJECT`: the table's tool is `project remove`, its ask built through `me` by `shapes::remove_project` with the chat template's grace, so a number `me` no longer lists sends nothing and a rerun after the deletion never reaches jig's kept answer [in flight: change 634].
- **Not yet:** 1: a settings file's landing rule has no `sets`, in
  `temper-settings-form` or `temper-client-tools`' `render_rule`.

- **Not yet:** 1: the groups `finding` and `need`, FINDING's form and the placeholders `AREA` and `PARTY`; `finding file`, `finding hand`, `finding route`, `finding backlog`, `finding drop` and `need ask` [in flight: change 749].

- **Not yet:**  the groups `qa` and
  `deployment`, absent from `temper-client-tools`' `table.rs` `GROUPS`.
   `repository receipts`, `qa marks`,
  `qa passes` and `hold list`. 1: `task move
  --under`, `task succeed --by`, `qa choose`, `task hold` and `project hold`.
   the missing area operations remain `areas.status.md` (Not yet, the whole document).
   the hello stop-bound units remain `results.status.md`, 1.
   the trailing-help command syntax remains `command-line.status.md`, 1.1.
  the missing joined ctl stories remain `testing.status.md`, 2.
  the real-loop connected-forge stories remain `testing.status.md`, 3.
- **Departs:** 1: the `ctl-words` request asks that an unsupported effort's
  refusal name both effort and model. Where `me` exposes no such model,
  the item still goes to the engine and its refusal names the model alone:
  the wire's `Refusal::Llm` carries no effort. The plan limits the local
  check to models `me` shows to avoid changing that protocol; extending the
  refusal is deferred in `README.md`, section 11.
- **Departs:**  `project` is area 1's (`jig/rows.rs`
  `PROJECT_SHOW`, `PROJECT_FUND`, `PROJECT_MAKE`), not area 3's; the placeholders add
  `HOST:PORT` and `URL`.  `settings show template|policy` takes
  `--revision` too; `landing show` takes `TASK [--project PROJECT]`, not
  `LANDING`; `landing list` takes no `--newer-than` or `--after`, and
  its `--ended` adds the ended to the live. 1: `task stop` places a
  hold over the task's subtree (`jig/rows.rs` `STOP`), as jig's `Stop`
  does (jig's `domain/people/acts.md`, 1), where its row holds the task;
  `hold lift` is keyed optionally (`Keyed::Optional`).  the question-number omission remains `results.status.md`, 1. the budget-print scaling remains `results.status.md`, 1. the pinned-account wait contradiction remains `results.status.md`, 1. the person-task amendment's missing arguments remain `results.status.md`, 1.  the authority-entry bound remains `bounds.status.md`, 1.

