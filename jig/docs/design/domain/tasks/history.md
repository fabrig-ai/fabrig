# Chronological task history

The public lifecycle facts of a task and the public acts on its work, read without replaying runs or reading their prose. The existing diagnostic `History` and conversation `Activity` keep their identity, order and consumers (`lifecycle.md`, 12).

## 1. Facts

- **Admission:** the task's creation clock, initiating actor and requester at that decision, not a requester that took it over later. A person acting from a conversation can see its title as source if they own and may read it. Admission of ordinary delegates preserves batch identity and membership, including which is the first batch; a batch's members are kept whole up to the tasks' batch ceiling, in the store and on the client's wire alike. Use the actual committed batch, not a timestamp or a wake; refusals and generated closers add no ordinary batch.
- **Start and end:** a start is the first accepted start, never a claim or retry. End is settled, with the ending class and cancellation actor when known. A delegate's public events on its parent are its admission, first start and end; amendments, messages and runs below it stay with the delegate. Generated closers do not contribute those public delegate events.
- **Public acts:** accepted amendments, placed holds, other holds and releases on the addressed task use the actor and typed hold facts available at the deciding step. Keep only a person's committed, direct words to the task, with their sender, not agent prose, delivery notices or answers. A read supplies a bounded snippet to its sender and no words from later amendments.

## 2. Need history

Record the transition that first exposes a question, form or other actionable need to a person or eligible role, and its accepted resolution separately. Preserve the need's identity, asking task, visibility and asking title and question facts, with the real actor of the resolution and an actual structured choice label where one was chosen. A relay or retry is not another ask or answer, and cancellation or withdrawal is not an answer. Historical needs follow the actual asker's ancestry recorded on exposure, not the task named in the relay's key or a later transfer. A closer's need is included by the same rule as any other need; current Inbox still serves current routing only. The reader must be entitled to see a need; only it can identify a resolution as its own.

## 3. Reading and keeping it

The client may ask for the addressed task's own history, direct lifecycle events and eligible need history across its tree in one chronological page, with no deeper public lifecycle events. Use descending committed wall time, ties by ascending source task and event identity. A page is limited to 32 events and the existing read byte bounds. Exclusive continuations bind to party, task and first-page snapshot. A later write cannot slip into the continuation when its wall clock moves backwards. Access is checked on completion as well as admission. Invalid or expired cursors are not empty answers.

Use a bounded, seekable index; do not make a client paginate through raw diagnostic history looking for the newest items, or make a read replay entire logs. Store indexed locators atomically with the retained history facts. Retain one event identity and bounded payload; locators may fan out along the actual bounded ancestry of a need, whereas a public delegate event belongs only on its task and direct parent. Retention and deletion hide results before erasing them and expire affected continuations. Bound candidates examined, frames read and bytes decoded, including filtered rows; return a continuing cut even with zero visible rows when scan room ends. An event beyond the configured byte bounds is a refusal, not a permanently looping cursor. Preserve available history from earlier records where the owner can prove it; legacy records that did not retain an actor, batch or resolution do not invent one. Keep existing store and wire versions.

## 4. Later

Event search, and browsing history no longer retained by the store.
