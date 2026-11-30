# Deferred questions: the goal's contracts

2026-11-30. The shapes the changes building `deferrals.md` share, binding
on them while the goal builds; no lasting document cites this one, and
the goal's last change deletes it. Names are Rust's; schema lines are
the tasks family's (`jig/crates/jig-protocol-store-tasks/schema/tasks-v13.schema`)
and the core family's (`jig/crates/jig-protocol-store-core/schema/core-v6.schema`),
written in each file's own style.

## 1. The vocabulary (jig-domain-contract)

- `ops.rs`: `pub enum DeferUntil { Answer { question: u64 }, Task { task: u64 }, At { at: Wall } }`,
  the act's `until` (`deferrals.md`, 3). Its own type, not a hold's lift
  event: the two name different sets.
- `ops.rs`, `MessageKind`: two variants after `NothingAwaited`,
  `DeferralMet { question: u64 }` and `QuestionReminder { question: u64 }`,
  `question` the question's own number (`deferrals.md`, 5). Each chooses
  the `question` part's reason, is always offered, and always wakes.
- `ops/acts.rs`, `Op`: `Defer { task: u64, question: u64, until: DeferUntil, words: Box<[u8]> }`,
  `task` the question's asker, as `Op::Message`'s `task` is its target.
- `ops/admission.rs`: `pub enum DeferralRefusal { NotOpen { question: u64 }, NotHeld { question: u64 }, NoBound { question: u64 }, Words, Answer { question: u64 }, Task { task: u64 }, AtPast, AtBound { question: u64, bound: Wall }, Circle { question: u64 } }`,
  each payload the number its words name (`question` N, but Q for
  `Answer`; `task` T), since a renderer reads the durable `Problem`
  alone; and `Problem` gains `deferral: Option<DeferralRefusal>`, none
  for every other refusal. A defer's refusal sets it beside `why`:
  `Refusal::State` for each, `Refusal::Circle { cut }` for `Circle`, the
  watch's own refusal for `Task`, `QuestionAnswered` with no `deferral`
  for an answered question, and an `at` until's timer refused for the
  subscription room is `subscribe`'s own refusal with no `deferral`
  (`deferrals.md`, 3, the refusals' table).
- The call answer: the domain's `Sent` call answer gains `deferred: bool`,
  false for every message sent; a defer answers `Sent { message: N, deferred: true }`,
  N the question's number.

## 2. The tasks child's records (jig-domain-tasks)

- `pub struct QuestionHolding { pub seen: bool, pub reminder: Option<u64>, pub reminded: bool, pub deferral: Option<QuestionDeferral> }`:
  `reminder` the pending reminder entry's number, `reminded` its once
  spent (`stuck.md`, 5).
- `pub struct QuestionDeferral { pub until: DeferUntil, pub words: Box<[u8]>, pub since: Wall, pub attempt: u32, pub condition: Option<u64>, pub met: Option<u64> }`:
  `condition` the subscription's number for a `task` or `at` until,
  `met` the pending met entry's number.
- `positions::QuestionLine` gains `holding: Option<QuestionHolding>`;
  `boundary::QuestionOffer` gains `holding: Option<QuestionHolding>` and
  `context: Option<QuestionDeferral>`, the context's `condition` and
  `met` none. `None` reads as a fresh holding.
- The entries' numbering, one request and its reply, as
  `QuestionEndedDue` is numbered:
  `pub enum HoldingEntryKind { Reminder, Met }`,
  `pub struct HoldingEntry { pub question: u64, pub kind: HoldingEntryKind }`,
  `Request::HoldingEntriesDue { task: u64, entries: Box<[HoldingEntry]> }`,
  and the core's reply `Event::HoldingEntries { task: u64, entries: Box<[NumberedEntry]> }`
  with `pub struct NumberedEntry { pub entry: HoldingEntry, pub number: u64 }`,
  routed back in the same decision. The child rechecks each entry
  against its holding as it applies it.
- The act's event: `Event::Defer`, carrying the call's `reply_to`, the
  project, the holder, its attempt, the asker, the question, the until,
  the words and the act's wall instant, with what the core stamps:
  `bound: Option<Wall>`, the asker's wait bound for the question
  (`own.rs`'s `question_bound`), none where it has none;
  `subscription: Option<u64>`, a fresh subscription number for a `task`
  or `at` until; and `reads_project`, as a watch's admission takes it.

## 3. The stored members

- tasks family:
  - `record QuestionHolding { seen: bool reminder: option u64 reminded: bool deferral: option QuestionDeferral }`
  - `record QuestionDeferral { until: DeferUntil words: bytes 200 since: u64 attempt: u32 condition: option u64 met: option u64 }`
  - `enum DeferUntil { answer: AnswerMessage, task: …, at: … }`, a
    record each in the file's style
  - `QuestionLine`: `droppable holding: option QuestionHolding = none`
  - `QuestionOffer`: `droppable holding: option QuestionHolding = none` and `droppable context: option QuestionDeferral = none`
  - `MessageKind`: `deferral_met: AnswerMessage` and `question_reminder: AnswerMessage`, after `passed_answer`
  - `TaskProblem`: `droppable deferral: option DeferralRefusal = none`, with `enum DeferralRefusal` its variants and their payloads (1)
- core family: `CallPartSent`: `droppable deferred: bool = false`.

The maps (`jig/crates/jig-protocol-store-records/schema/tasks.maps`) and
the generated files follow from these.

## 4. The host tools' declaration (temper-engine-smith)

`message`'s schema gains `"defer"` in `form`'s enum and an `until`
object of three optional integer members, `answer` and `task` (minimum
1) and `at` (minimum 0); `question` serves the answer and defer forms.
Decoding refuses an `until` naming other than exactly one member, and
any `until` outside the defer form. The contract moves to version 16,
its text kept as `contract/host-tools-v16.txt`; `message` takes an
identity adapter in each kept version whose line differs.
