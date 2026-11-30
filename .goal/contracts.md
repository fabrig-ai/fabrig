# Contracts: answers kept until recorded

Shapes the goal's changes share, binding while the goal runs. The lasting design is `jig/docs/design/domain/tasks/messages.md`, 2, *Answers to its own questions stay until a run records them*; `jig/docs/design/domain/engine/briefs.md`, 1.3; `jig/docs/design/domain/tasks/lifecycle.md`, 2; `jig/docs/design/protocol/store/records.md`, 1, *Kept answers beside them*.

## 1. The domain's one list

- `jig_domain_tasks::TaskRecord.unrecorded: Box<[Word]>` keeps its type and its order: every message the task keeps unrecorded, in increasing `Word.number`. It holds, beside directing words (`MessageKind::Words`), kept answers: whole `Word`s whose `kind` is `MessageKind::Answer { question }`, exactly as the inbox held them, `from`, `at`, `eligible` and `words` unchanged.
- No other kind enters it. A reader that means words alone filters by `MessageKind::Words`.
- `words_woken` keeps its type and meaning for both kinds: the newest unrecorded message, words or answer, that has woken an idle park.

## 2. The stored member

- The tasks family's schema (`jig/crates/jig-protocol-store-tasks/schema/tasks-v13.schema`) gains, at the end of `record TaskInterests`, after `notice_credits`: `droppable unrecorded_answers: list 130 Word = []`, bounded as `inbox` is.
- Encoding (`jig/crates/jig-protocol-store-records/src/codec/tasks/record.rs`, `inbox`) writes each `unrecorded` entry whose kind is `Answer` to `unrecorded_answers`, every other to `InboxItem::Unrecorded`, as today. Decoding (`read_inbox` and its callers) merges both into `unrecorded` by `Word.number`, ascending.
- A value without the member reads with none; a build without it drops the member (`jig/docs/design/protocol/store/layouts.md`, 5.6).
