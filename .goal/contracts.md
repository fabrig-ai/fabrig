# Contracts: what everyone waiting sees of a deferral

Binding while this goal runs; gone when it lands. The shapes the goal's
changes share, beside the lasting design they build:
`jig/docs/design/domain/engine/waits.md`, 2, 4 and 8;
`jig/docs/design/client/domain/contract/documents.md`, 1, *Its waits*;
`temper/docs/design/domain/forge/waits.md`, 4;
`temper/docs/design/client/ctl/results.md`, 1 and 2;
`temper/docs/design/client/ctl/areas-forges.md`, 1 (`change show`);
`temper/docs/design/client/pages/waits.md`, 2;
`temper/docs/design/domain/agent/tools.md`, 5 (`read_task`).

## 1. The engine's record

- `jig_domain_contract`'s `Wait` (`src/parts/lines.rs`) gains a last
  member, `pub deferral: Option<WaitDeferral>`, outside the wait's
  identity (task, kind, object, *since*).
- Beside it, in the same file and re-exported wherever `Wait` is:

  ```rust
  /// A holder's deferral of the question a wait is for (jig/docs/design/domain/engine/waits.md, 2).
  pub struct WaitDeferral {
      pub until: DeferUntil, // jig_domain_contract::ops::DeferUntil, as it is
      pub words: Box<[u8]>,  // the holding's reason, 1 to 200 bytes on one line
      pub since: Wall,       // the act's instant, QuestionDeferral::since
  }
  ```

  derived as `Wait` is. It projects `jig_domain_tasks::QuestionDeferral`
  without `attempt`, `condition` and `met`.
- Filled on a `question` wait, and on a `party` wait for a question,
  from the question's current holding (offer's holding when offered,
  else the first holder's position), as `jig-domain-tasks`'
  `deferrals.rs` `current_deferral` finds it; `None` everywhere else,
  reported procedure waits included.

## 2. The holder's received questions

- The engine's task document (`jig_domain_core_vocabulary`'s
  `documents::Task`, `src/documents/task_tree.rs`) gains
  `received: List<Wait>` and `received_count: u32`: each question whose
  current holding is the task's, as the asker's own `question` wait
  record for it (equal to the one the asker's document lists, `hears`
  and `deferral` included), oldest first by *since*, then by question
  number, at most the document's `lines`; `received_count` counts all.
- `jig_domain_core_vocabulary`'s `reads::run_task::TaskRead` gains the
  same two, `received: Box<[Wait]>` and `received_count: u32`, computed
  by the same function the document uses.

## 3. The client wire (`jig-client-protocol-wire`, `schema/client-v45.schema`)

- Added after `Wait`'s `hears`:
  `deferral: option WaitDeferral = none`, with
  `record WaitDeferral { until: WaitUntil words: text 200 since: u64 }`
  and `enum WaitUntil { answer: WaitUntilAnswer, task: WaitUntilTask, at: WaitUntilAt }`,
  each a record of one `u64` (`question`, `task`, `at`).
- Added at the end of `Task`:
  `received: list 32 Wait = [] received_count: u32 = 0`.
- No version moves; the layout's fingerprint does
  (`jig/docs/design/protocol/client/versions.md`, 1).

## 4. The client's contract (`jig-client-domain`)

- `contract::waits::Wait` gains `pub deferral: Option<WaitDeferral>`.
- `contract::waits::WaitDeferral { pub until: DeferUntil, pub words: Text, pub since: Wall }`,
  `Text` the type `contract::documents::UnreadWords::head` uses.
- `contract::waits::DeferUntil { Answer { question: u64 }, Task { task: u64 }, At { at: Wall } }`.
- `contract::documents::Task` gains `pub received: List<Wait>` and
  `pub received_count: u32`.

## 5. Words

- ctl's text and JSON: `temper/docs/design/client/ctl/results.md`, 1
  (*`waits:`*, *`received:`*, the `waiting on:` line) and 2 (*A task's
  waits*).
- The web and terminal words: `temper/docs/design/client/pages/waits.md`, 2, *Deferred*.
- `read_task`'s lines: `temper/docs/design/domain/agent/tools.md`, 5.
- `change show`: `temper/docs/design/client/ctl/areas-forges.md`, 1.
