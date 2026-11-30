# A work's documents: contracts

The goal's own, 2026-11-30, while goal C2 of
`../../draft/one-door.execution.md` runs: the shapes its changes share
and no other area reads, binding as any delivered design section does.
No lasting document cites it; a last change deletes it and its status.
The behaviour is `README.md`'s.

## 1. The worker's wire

In `temper/crates/temper-protocol-worker-wire/schema/worker-wire-v1.schema`,
its version frozen, every member added with a default:

```
record DocumentsItem { tag: u64 name: bytes 1024 remote: bytes 1024 git: option bytes 4096 identity: u32 account: option u64 reference: bytes 1024 start: option fixed 32 writable: bool }
versioned record Items { ... documents: option DocumentsItem = none droppable }

enum DocumentEdit { added, changed, removed }
record EditedDocument { name: bytes 128 edit: DocumentEdit }
record DocumentsChange { files: list 64 EditedDocument patch: bytes 16384 cut: u64 }
record Admit { ... documents: option DocumentsChange = none }

record Saved { repositories: list 64 SavedRepository documents: option Landing = none }
enum DocumentsLanding { landed: Commit, moved, explained: PushFailure, failed }
record DocumentsEnd { landing: DocumentsLanding }
enum Ask { ... documents: DocumentsEnd }
```

- **`DocumentsItem`,** down, on the assignment of a run that holds
  documents (`README.md`, 3 and 5): `tag`, `remote`, `git`, `identity`
  and `account` as a `Repository`'s, for the project's home; `name` the
  directory's; `reference` the ref's full name,
  `refs/temper/<prefix><root>/d<task>`; `start` the commit the directory
  is prepared at, none for an empty one, and for a writable item the head
  the run's first save is leased at; `writable` whether the run saves it.
- **`Admit.documents`,** up, on the ask of every push to a documents ref,
  and only there: its `branch` then holds the item's `reference` whole,
  its `expected` the item's `start` or the run's own last documents push,
  none for the first, and its `offer` is none. `files` names each file
  the save adds, changes or removes, in name order; `patch` is their
  unified diff in that order (2), `cut` the bytes past 16,384 left out.
- **`Saved.documents`,** up, the outcome of a writable item's save as
  the run ends, none where the run held none: `landed` saved at the
  commit, `unchanged` nothing new, `explained` refused by the bounds
  (`reason` `refused`, the refusal's words as its diagnostic) or a push
  that failed with its reason, `moved` stale, `failed` otherwise.
  `conflicted` and `refused` don't occur.
- **`Ask::documents`,** up, the outcome of a documents push as it ends
  (`README.md`, 4, *Settled*), at a delivery or as the run ends, asked
  before the attempt's next push or its `Saved`, and its answer awaited:
  `landed` at the pushed commit, `moved` where the lease refused it,
  `explained` with the push's failure or `failed` otherwise, as
  `Landing`'s variants of those names; `Landing`'s `unchanged`,
  `conflicted` and `refused` don't occur, since a save that pushes
  nothing asks nothing, so the ask's own enum holds the four alone and
  its bound stays within jig's ask ceiling (a payload is a record, so
  `DocumentsEnd` wraps it). Each side's domain maps it to its own
  `Landing`. The engine answers `kept` once the decision
  settling it is committed, and `unadmitted` with words where the
  attempt isn't its task's live one or has no documents push awaiting
  its end. Asked again after a lost answer, the attempt's last told
  push is answered `kept` again, deciding nothing: `landed` at its
  commit once confirmed, `moved` once refused, and `explained` or
  `failed` whatever its read has since settled. A push told `explained`
  or `failed` keeps its entry *sent* for its read; a lost attempt's
  untold push turns *uncertain* (`README.md`, 4, *Settled*).
- **The engine's side** asks the run's step-7 save for every run whose
  item is writable, whatever its saving policy, so the save as it ends
  is made.

## 2. The line diff

`skein/docs/design/runtime/lib-bytes.md`, 1.4, in
`skein/crates/skein-lib/src/diff.rs`: `diff::unified`'s own types are its
implementer's to name. The worker's save (1) calls it once per file the
save adds, changes or removes, in name order, into one buffer of 16,384
bytes; the client's `documents change` (`README.md`, 8) calls it per file
into a buffer of its own bound.

## 3. The store

In `temper/crates/temper-protocol-store-codec/schema/store-v25.schema`,
no version moving:

```
enum DotGoal { unrecorded, goal, project, documents }
record Documents { work: u64 repository: Repository reference: bytes 1024 head: option fixed 32 = none saved: option CopySave = none }
record CopyOffer { ... documents: option fixed 32 = none }

record DocumentFile was GoalPlanFile { name: bytes 128 bytes: bytes 65536 }
record KeptFiles was KeptGoalPlan { files: bytes 266624 pieces DocumentFile left: u64 }
enum KeptState was GoalPlanState { reading, kept: KeptFiles }
record KeptDocuments was GoalPlan { work was goal: u64 repository: Repository commit: fixed 32 state: KeptState }
enum Value { ... kept_documents was goal_plan: KeptDocuments documents: Documents }
```

- **`Documents`,** the documents' record (`README.md`, 2), keyed by
  `work`, its task: `head` as temper's settled saves leave it, `saved` the
  last save's outcome and when, as a copy's save is kept.
- **`KeptDocuments`,** `GoalPlan` named for any work: its reading,
  states and erasure as `../forge/goal-plan.md`, 7 says.
- **`CopyOffer.documents`,** the documents' commit the offer keeps
  (`README.md`, 6).
- **In the forge's vocabulary** (`temper-engine-domain-forge-vocabulary`)
  the records keep these names: `Documents`, `KeptDocuments`, and
  `DotGoal::Documents`; `CopyOffer`'s member `documents`.
