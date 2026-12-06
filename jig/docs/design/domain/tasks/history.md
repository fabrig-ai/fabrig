# A task's timeline

A task's timeline is what a person reads of its life: the public acts on it and on its direct parts, and the needs asked and answered anywhere in its tree, newest first. It keeps only what no record a reader already has holds. A task's making and its end, and each part's end, are in their documents, so the timeline has no event for them. The diagnostic `History` and the conversation's `Activity` keep their identity, order and readers (`lifecycle.md`, 12): they hold amendments, attempts and holds among much else, in key order, which a reader of a dozen lines would read to their end.

## 1. Its events

Each event is written in the decision that makes its fact, at that step's wall clock, and numbered from 1 in its source task's own sequence. There are six kinds:

- **Parts planned or added:** a batch of the task's ordinary delegates admitted together, with its members, whole up to the tasks' batch ceiling in the store and on the client's wire alike, and whether it is the task's first batch. A refusal adds no batch, and a generated closer is never a member.
- **A first start:** the task's first accepted start, never a claim or a retry.
- **Words:** a person's own words to the task, with their sender and a snippet of at most 256 bytes that only the sender reads. An agent's words, a notice or an answer is no such event.
- **Amended:** an accepted amendment, with who made it.
- **Held and released:** a hold placed, or its reason changed, with who placed it where the hold has an owner; a release, with who released it.
- **Needs asked and answered** (section 2).

## 2. Need history

A need is asked when a question, a person task, a proposal or an escalation is first routed to a person or an eligible role, and answered when its resolution is accepted. The asked event keeps the need's identity, its asking task's title (shown as it stands at the read, section 3), its question as the Inbox words it, and who may see it. The answered event keeps the same identity, who answered and, where one was chosen, the chosen option's label. A relay or a retry is no second ask or answer, and a cancellation or a withdrawal is no answer. A closer's need counts as any other. The Inbox still serves only current needs; a reader sees either event only where they may see the need.

## 3. Kept and read

- **On whose timeline:** an event is on its source task's timeline. A first start is on its task's direct parent's too, unless the task is a closer. A need's two events are on the timeline of each of the asking task's requesters, up to its root, as its ancestry stood when the need was asked.
- **Kept:** each event is a row of the tasks family for each timeline it is on, its key that task, then the event's wall time newest first, then its source task and number (`01 01 35 <task> <newest wall> <source> <number>`), its value the event: number, wall, source task and title, kind. A timeline is its task's rows in key order, with no index beside them. A task's rows are erased with its other rows. An event about a task that was erased stays on its requesters' timelines.
- **Read:** `Timeline { task, after }` (`../../client/domain/contract/reads.md`, 1) answers a page of at most 32 of the task's events, newest first, within the read byte bounds, and a cursor where more remain: the last row's key, opaque to the client. The next page starts past it. A page that skips rows the reader may not see comes back cut, with fewer rows or none, and its cursor. Access is the task read's, checked when the read completes too. An event written later sits before the first page and shows on the next first page. A clock that stepped back may put an event out of order, and nothing guards against it.
- **Titles at the read:** every task a page names, each event's source and a batch's members, comes back with its title as it stands when the page is read (`README.md`, 3, *Its title*), never as it stood when the event was written: a live task's from its row, an ended one's from its summary. The title an event keeps, the task's title when the event was written, its name where it had one, is shown only for a task jig holds neither of, as one erased. The read loads the summary of each ended task its page names once, after the store has selected the page and before it answers; a task in memory needs no load. So a rename, or an amendment of an unnamed task's words, shows on the next read of every timeline that names the task, its events from before included. The client's wire keeps the event's `title`: it carries the title at the read.
- **Nothing before it:** a task recorded before its timeline has no events from before. Its making and its end still show, from its document; nothing is backfilled.
- **Layouts:** the tasks family and the client's wire change their layouts, their versions unmoved. The layout dev.fabrig.ai runs holds no timeline (`temper/tests/codecs/deployed/`), so no plan, job or tombstone converts one.

## 4. Later

Event search, and browsing history no longer retained by the store.
