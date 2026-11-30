# Cards on inbox rows

Provisional, 2026-11-29. From `temper/docs/design/draft/steady-pages.md`, sections 4 and 5, goal S1 of `temper/docs/design/draft/steady-pages.execution.md`. A party's inbox is watched by project, and each of its rows carries what its card draws: jig's own document of the row's object, and an application's parts, as a task query's rows carry theirs (`parts.md`), so that a page draws a project's needs from one watch, with no read per card. The engine's side is `../../../domain/engine/views.md`, 2.

## 1. In one page

- **By project** (2): the `inbox` subject names a project or none; naming one, its window is cut from the entries that show in it, with their totals.
- **A row carries its card** (3): the document its object's read answers, from live state, its texts at their bounds, each cut text continued by a read that has it whole; a card past a card's bytes left off, and saying so.
- **And its parts** (4): a need's row carries an application's parts, made, marked and kept as a task row's are.
- **Marked** (5): as the party's inbox, and as a row's card or parts move.
- **On the wire** (6): jig's client wire, its layout moved, its version kept.

## 2. The inbox by project

- **`project`,** an optional key of the `inbox` subject (`watches.md`, 1.1), part of it as a query's keys are: two watches naming different projects are two subjects. Naming none, the watch is the party's whole inbox, as before.
- **Naming one,** its document is the party's entries that show in that project (`documents.md`, 1, *an inbox*, `shows_in`): an entry whose `projects` names several shows in each of theirs.
- **Filtered before its window:** the entries that show in the project are taken in the inbox's order, needs then updates, and the window is cut from them, so a window holds as many rows as the project has, up to its size. Its totals count the project's entries, its needs exactly, and its `next` says there are more of them. A party's other projects' entries never take a row of it.
- **Admitted** on the party's role in the project, as a task query naming it (`watches.md`, 1.1): a party with none is refused not allowed, and a party who loses their role has the watch ended, as for any subject they may no longer see (`watches.md`, 1.2).
- **The read keeps its filter:** the `inbox` read and its project filter are as before (`reads.md`, section 1).

## 3. A row carries its card

- **`card`,** on every row of an inbox watch, of either group, with or without a project: the document its object's read answers (`reads.md`, section 1), of the object the row's card key names (`documents.md`, 1, *a proposal, an escalation, a question, a person task, a result*): a question, with its words and its choices; a proposal; an escalation, its held task and why it is held; a person task; a result. A reply's row carries none: its `reply` line is what its card draws. A read carries none: its rows are as before.
- **Made as the read makes it,** by the same code, with the same visibility and acts, for the party the watch is theirs, when the delivery is made.
- **From live state:** from what the engine holds live, as the object's read answers from it. A row whose object's read would load from the store carries none, and the client reads that card as before. A making waits on no load for a card: a need waits on a live task, so a need's card always comes.
- **To their bounds, with a continuation:** each text is bounded as in its object's document (`documents.md`, section 3), cut at a character's boundary and saying so. A text cut is read whole where it is whole, and only once the person opens its card: a question's words, and a task's proposal's reason, in the asking task's activity (`documents.md`, 1); a person task's specification and a result's report by `task_text`, from the offset the card's bytes end at (`reads.md`, section 1).
- **A card has its bytes:** the engine's documents limits name a card's bytes, its encoding on the client wire; jig's standard profile sets 64 KiB. A card whose encoding passes them is left off its row, and the row says so (`left_off`), apart from a row with no card: a card's texts are bounded each, not together, so a proposal of many tasks, each with long words and parameters, can pass any one document's bytes. The client reads a card left off by its object's read, every such card a load or a delivery leaves off in that page's one exchange with its other reads (`temper/docs/design/draft/steady-pages.md`, section 4, *What a delivery starts goes in one exchange*), never one request per card.
- **Fits the client:** the engine's documents limits name an inbox's bytes, and the window is clamped at admission (`watches.md`, 1.2) to the most rows that fit them, each with its line, its card at a card's bytes and its parts at their bytes, never fewer than one, its `next` saying there are more. That may be fewer than the engine's rows: a page reads on by `next`. Limits whose one such row passes an inbox's bytes, or whose card's bytes are zero, are refused at construction. An application keeps its client's document bytes (`../client/README.md`, section 11) at least its engine's inbox bytes, checked where its limits are derived, as a task query's parts' bytes are (`parts.md`, 4). jig's standard profile sets them to 1 MiB, the receiving clients' document bytes, so no client's limit moves.

## 4. And its parts

- **`parts`** on the `inbox` subject, at most 4, each a `PartAsk`, as a task query's (`parts.md`, 2): part of the subject, checked, served and answered `not_served` or `unknown` the same way.
- **A need's row carries them,** one per part named, in the subject's order; an update's row carries none, and jig's link checks each group so (`parts.md`, 3).
- **Made by the owner's connector, through the root,** from the line of the row's task, as a task query's rows' parts are (`parts.md`, 4): the core hands it the live lines of the need rows' tasks. A need whose task the engine does not hold live answers each part `nothing`, and no connector is asked.
- **Busy, nothing and the digests** are a task row's (`parts.md`, 3 and 5): a part refused busy is kept by the client and made again when its load frees; a row is identified by its `cursor`.

## 5. Marked

- **As the party's inbox** (`watches.md`, 1.2): a party's entries, role or pool touched mark every inbox watch of theirs, with or without a project.
- **As its rows' cards and parts move:** a task touched marks the inbox watches holding a row whose card shows it, as chips naming it are marked; a commit to an input of a part a watch names (`parts.md`, 5) marks the inbox watches holding a need row of that task. What a watch holds is its window's rows, so the comparison is bounded as a chip's is.

## 6. On the wire

jig's client wire at its version, 44, its layout moved and named by its fingerprint (`../../../protocol/client/versions.md`, section 1), adds:

```
record SubjectInbox { window: u32 project: option u32 parts: list 4 PartAsk }
enum Card { question: Question, proposal: Proposal, escalation: Escalation, person_task: PersonTask, result: ResultDocument, left_off }
record InboxEntry { ... card: option Card parts: list 4 RowPart }
```

`InboxEntry`'s other fields are as before, in their order; each record of `Card` is its read's, and `left_off` a card left off for its bytes (3).

## 7. Open questions

- **Narrower marks:** a decision touching a party's entries marks every inbox watch of theirs, a project's among them, even where no row of it changes, and the engine makes the document to find it equal (`watches.md`, 1.2). Default: compare first, and narrow the marks only if the engine's time shows it (`temper/docs/design/draft/steady-pages.md`, section 10).
