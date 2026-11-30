# Contracts: a message no task can read passes up

Binding while the goal runs, for the shapes its changes share. The
lasting design is `jig/docs/design/domain/tasks/messages.md`, 5; the
store's form, `jig/docs/design/protocol/store/records.md`, 1, *A passed
word keeps its mark*.

## 1. A passed word's mark

- `jig_domain_contract::Passed { task: u64, requester: bool }`, in
  `jig/crates/jig-domain-contract/src/ops.rs` beside `Word`, deriving
  what `Word`'s neighbours derive (`Clone, Copy, PartialEq, Eq, Hash,
  Debug`), and re-exported wherever `Word` is (`jig_domain_tasks`).
  - `task`: the number of the task the message was addressed to, the
    one it passed up from.
  - `requester`: true where the word is held for the requesting person
    of the task whose inbox holds it (messages.md, 5, *at a person*);
    false where its holding task is its reader.
- `Word.passed: Option<Passed>`, the last field of `Word`: `None` for
  every word that did not pass, and for every word an earlier build
  wrote.
- The tasks family's schema (`jig-protocol-store-tasks`,
  `tasks-v13.schema`): `record Passed { task: u64 requester: bool }`,
  and on `record Word` the member `droppable passed: option Passed =
  none`.

## 2. Words held for a person

A words message (`MessageKind::Words`) in a live task's inbox is held
for a person, and is theirs, where either holds:

- **a person task's:** its holding task's executor is
  `Executor::Person(_)`. It is for its taker while one holds it,
  otherwise for its address: `Whom::Person(n)` or `Whom::Role { .. }`.
  Every words message in its inbox is, marked or not.
- **passed to its holding task's requester:** its `passed` is
  `Some(Passed { requester: true, .. })` and its holding task's
  requester is `Party::Person(p)`. It is for `p`.

Such a word:
- wakes nothing;
- is never offered to a run or a step of its holding task, nor carried
  in a `RunContext`'s inbox;
- is taken by no fence;
- leaves the inbox only by its person's `Seen` over that task's words,
  or with the task's end;
- counts in its holding task's inbox bounds, messages and bytes.

The pass-up change writes the second form and keeps the rules above
for both forms. The inbox change derives the person's entries from
both forms and takes the words by `Seen`.
