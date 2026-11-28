# contracts: a goal's own plan, while it is built

The shapes the changes building `goal-plan.md` share and no other area
reads, binding while they run (`../../draft/design-economy.md`, 4.3).
The lasting design is `goal-plan.md`, and the stored and sent forms are
its and `../../protocol/store.md`, 2's. The goal's last change deletes
this document and its status.

## 1. Whose `.goal/` is

Made by the change that records it (`goal-plan.md`, 2); read by the
delivery's, the check's, the record's and the close's changes.

- **`DotGoal`,** a public enum of the forge domain's vocabulary crate
  (`temper-engine-domain-forge-vocabulary`), beside its `Hold` record:
  `Unrecorded`, the default, `Goal` and `Project`. `Hold` gains
  `dot_goal: DotGoal`, and its stored form the field with its default.
- **`Domain::dot_goal(&self, branch: &Name) -> DotGoal`** in
  `temper-engine-domain-forge`: the hold of that branch's answer,
  `Unrecorded` where the branch has no hold or its hold no record.
- **The probe,** a module `dot_goal` of `temper-engine-domain-forge`:
  `pub(crate) fn read(head: Commit) -> Read`, the pinned `Read::File` of
  `.goal` at `head`; and `pub(crate) fn answered(head: Commit, answer:
  &Answer) -> Option<Probe>`, `None` where the answer is no answer (a
  failure, another commit or path), with `pub(crate) enum Probe { None,
  Holds { files: Box<[Box<[u8]>]>, others: u32 } }`: `files` the names of
  the regular files at `.goal/`'s top level whose names end `.md`, in
  name order, at most 32, and `others` the count of every other entry it
  lists; a `.goal` that isn't a directory is `Holds` with no files and
  `others` 1. The making, the check and the closer each read through it.

## 2. A prepared landing

Made by the change that lands a goal by its prepared head
(`goal-plan.md`, 4); read by the check's, the record's and the close's
changes.

- **Bytes parameter 21,** its source: the goal's own branch's name, as
  parameter 3 names a branch.
- **`ChangeRow`** (`temper-engine-domain-forge-vocabulary`) gains
  `source: Option<Box<[u8]>>`, that name; `source_head: Option<Commit>`,
  the source tip it last took; and `prepared_base: Option<Commit>`, the
  base tip its last preparation was asked for. A change with a `source`
  is a prepared landing; its `branch` is its own.
- **`prepared_change`,** in `temper/crates/temper-engine-domain/src/route/forge_route.rs`
  beside `chat_change`, taking what `chat_change` takes but its
  `branch`, and the source branch's name in its place: the delegate for
  a prepared landing, its own branch named in its batch as a change's
  own is, held by it. The close's change makes the closer's land step
  and `"branch": "mine"` with it where the goal's hold says `Goal`.

## 3. The check's `.goal/` part

Made by the check's change (`goal-plan.md`, 5); read by the close's.

- **`ChangeRow`** gains `goal_base_released: bool`, false by default.
- **The change's hold cause** `GoalBase`, appended to `Cause` in
  `temper-engine-domain-forge-change` (`change/repairs-releases.md`, 2),
  and to its stored form.
- **The no-change ending** of a landing on the goal's held branch whose
  head or base holds `.goal`, its words as `goal-plan.md`, 5 gives them;
  the closer reads it as any landing that ended without landing.

## 4. The plan's record

Made by the record's change (`goal-plan.md`, 7); read by the close's.

- **`goal_plan::keep(d: &mut Domain, goal: u64, repository: Repository,
  commit: Commit)`,** in a module `goal_plan` of
  `temper-engine-domain-forge`: saves the goal's `GoalPlan` row as
  `reading` at that commit, in the decision of the step that calls it,
  and drives its reads from there until the row is `kept`. Called by a
  prepared landing as it is told it landed, and by the closer for a goal
  whose only diff is its plan, before it reports.
