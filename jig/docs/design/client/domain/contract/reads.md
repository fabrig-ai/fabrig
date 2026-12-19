Contract: the reads a party's client asks jig's engine, task queries and a project's waits among them, and how each is answered; applications' clients and the pages that list and page through tasks depend on it.

# Reads

A read asks for one document, or one page of a list, and is answered once, with the document or why there is none. Its records are the client wire's `Read`, `ReadAnswer`, `ReadValue` and `ReadNone`, in [`client-v45.schema`](../../../../../crates/jig-client-protocol-wire/schema/client-v45.schema); an application's reads are its own records, naming their owner, scope and window. The documents they answer are [`documents.md`](documents.md); the area's map is [`README.md`](README.md).

## What a read is

- **It decides nothing and needs no key.** Its answer is made from the engine's state as it is, which may run ahead of the store by the commits in flight, so it is held until the last commit made is durable: what a party reads is never lost by a crash.
- **jig's reads:** `me`; a task, a proposal, an escalation, a question, a person task, a result, from live state or, once ended or decided, the store; an ended object; a task's history, its activity a page at a time from its end, a page beside an activity line, one committed turn, its timeline, its processes and a process's output; a task's source text a chunk at a time (`task_text`); the inbox, a group a page at a time, filtered by project, kind or root; a task query's page; a project's waits; a project, its spend and its notes; one message's words at a task; the deployment; the settings, one setting whole, a revision and the revisions. An application's read goes to its owner's connector through the engine's root.
- **Pages** are within a row and a byte bound, and carry a cursor for the next, or say there is none. A cursor is opaque.
- **An ended task is a finished read:** opening its task or tree watch delivers its retained document once, then ends the watch. A client waiting for a condition tests that first document too.
- **Task source text** (`task_text`) reads a task's specification words, its effective instructions or its kept report words by byte offset, a chunk at a time, each chunk ending on a character's boundary, with the source's total and the next offset. An offset not on a boundary or past the end is unknown. After an amendment, a client reads again from zero.
- **Notes are read by scope:** the deployment, a project, a resource, a task's goal, or a party's own preferences, each answered whole. A party's own scope is read, corrected and deleted by that party alone; anyone else's read of it is unknown. A project's goals' notes are listed by one read, their bodies left empty.
- **A turn** is named by its task, its attempt and its number, read once and never watched, with the access of the task's activity. To a party other than the task's requester, its preferences and its private tools' calls are withheld. It may answer too large, with its size, or malformed.
- **A revision** is read by its number by a party who may read the settings: its record and its items, an application's with their sizes alone; *forgotten* past the history; unknown past the newest. **`revisions`** pages the history newest first; it is read, never watched.
- **A deleted project's read** answers *gone* to any signed-in party; its other reads, requests and watches are unknown, as a project never made.

## Why a read has no document

- **Unknown:** nothing there, or nothing the party may see.
- **Busy:** the engine's loads are full and as many reads already wait.
- **Gone:** a deleted project, or what the store no longer holds.
- **Signed out**, **version not served**, as for any request.
- **Too linked:** the row at the read's position needs more joins than any read allows, naming the bound, so a client never reads that position again in vain.
- **Malformed:** an answer that cannot be encoded within the wire's bounds, or, at the client, decoded within its receiving bounds. A decoding failure alone never asks for another attempt.

## Task queries

- **A task query** (`TaskQuery`) selects tasks by any conjunction of a fixed set of keys: project; requester (a party or a task); root; parent; label; phase class (working, waiting, held, closing, ended); executor kind; tracked; work roots only. Its rows are task lines, and it may name an application's parts each row carries ([`parts.md`](parts.md)).
- **Its orders:** by number, ascending; last change or last activity, latest first; priority, ascending, tracked before untracked; or ended at, latest first, the live group then by number. Ties go by number, ascending.
- **Live first, then ended,** in two groups, each with its own cursor. Live tasks are scanned in the order asked. Ended tasks come from the store's indexes, latest ended first: a party's by party and label; a task's ended delegates; a project's ended work roots; a project's ended tracked tasks; otherwise only a project's tasks flagged *listed*, by label. Where no index applies, or the phase excludes ended tasks, the query has no ended group.
- **Other keys filter as a page walks,** so a page that reached its bound holding none comes back cut and empty, with its cursor; every page that goes on carries one.
- **A cursor belongs to its index:** one of another index is refused unknown, and the client starts again at the first page, replacing its list.
- **It is watched** as `tasks{query}` ([`watches.md`](watches.md)); its answers carry its ended group's mark ([`parts.md`](parts.md)).
- **It does not serve** full-text search, ended tasks filtered by outcome, resource or spend, keys valued by a procedure's parameters, or ended tracked tasks across projects.
- **Retention:** an ended task forgotten once read leaves the indexes once its requester has read its result and turns and no live task names it; a kept one stays to the deployment's retention horizon.

## A project's waits

- **`waits`** lists every wait of each live task of the project the party may read, each once, at the task it waits at, with the task's chip.
- **Filters,** each optional: a wait's kind; a party (a wait at the party or a role it holds there, or one the party or such a role hears); and *due*, a duration: the waits whose bound is at or before now plus it, those past included.
- **Its now** is the engine's wall time as it serves the first page, kept in the cursor so every page of one read orders and filters by one instant.
- **Order,** in three groups: overdue waits whose bound has passed; every other wait with a bound; waits with no bound. The first two by bound, earliest first, then by task number; the third by task number. A procedure's reported wait beside a live delegate takes the earliest place among the waits below its task, so it is listed before the waits it explains.
- **Read, not watched:** a wait's place moves with the clock as well as with commits. A client reads it again to have it current.
