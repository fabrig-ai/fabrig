# `see`'s lists, page by page

How a list that Ask temper's `see` reads as the person goes on past its first
page: which lists go on, the page a `more` token carries, the words of a page,
and what Ask temper's instructions say of a list it has not read to its end. It
adds to `ask-temper.md`, section 1, whose token, bound and answers it keeps. It
comes from Free Ekanayaka's finding of 2026-12-06: `see goals ended` answered
`ended goals of project 2, fabrig: 0 or more` with no row and no way to read
on, twice, and the chat told its person that a goal it had not read was not
there.

## 1. Which lists go on

- **A list goes on where its read answered where to read on:** a task
  query's group with a cursor, its live group (`tasks`, `goals`, the
  status charter's `goals`, `task N tree`'s live delegates) or its ended
  group (`goals ended`, `task N tree`'s ended delegates); the inbox's needs
  with a cursor (`inbox`); a task's activity with earlier events (`task N
  activity`). Each such list is read on, page by page, from its address
  (2).
- **`task N tree` goes on group by group:** its first part lists both
  groups' first pages, as now. Where its live group goes on, its token
  reads on the live group, and a part read so lists the live group alone;
  the part on which the live group ends gives, where the ended group goes
  on, the ended group's token, from the ended group's first page, which
  every read of the tree answers; a part read on the ended group lists it
  alone. So both groups are read whole, each row once, and nothing is kept
  between calls.
- **A summary names where its list goes on:** `me`'s list of what waits on
  the person, where more wait, ends `more wait on you: see inbox`; the held
  tasks of `project`, where more are held, `more are held: see tasks`. A
  summary has no token of its own.
- **A list cut with nowhere to read on** stays as `ask-temper.md`, 1 says
  it: a document cut by its bound (`project`'s people, `task N`'s delegates
  counted, `changes`' queues) says how many it shows and that the rest
  were not read. There is no page to give.
- **The page is the list's, never the reports':** `goals` and `goals
  ended` read the project's notes for their goals' headlines after the
  goals (`ask-temper.md`, 1); a part read on reads them afresh for its
  page's goals.

## 2. The page in a token

- **The token** is `ask-temper.md`, 1's, the address's words joined by `+`,
  `@` and the decimal byte offset, then, for a part read from a list's page
  past its first, `.`, the group's letter and the page: `l` a task query's
  live group, `e` its ended group, `n` the inbox's needs, `a` a task's
  earlier events. The page is jig's cursor for that group, in the bytes jig
  gives a client for it (`jig-protocol-engine-clients`'
  `translate::cursor`, the bytes `task list --after` takes, jig's
  `client/domain/contract/reads.md`, 1), written in lowercase hexadecimal:
  `goals+ended@0.e0a…`. Its group must be one its address lists; any other
  token, and a page that does not decode, is an unknown address.
- **Its bound:** `see more TOKEN` is an address, at most 512 bytes once
  trimmed (`ask-temper.md`, 1), so a cursor is written only where its
  token fits. A cursor too long for it gives no token, and the list's
  heading says the rest cannot be read on from here, the one case a list
  that goes on gives no `more:`. The token is not the draft's short one
  (`../../draft/ask-temper.md`, 5.1), since it carries the position
  rather than the root keeping positions per call (`../../draft/ask-temper.status.md`).
- **Decoded, then read as the person:** `temper-engine-smith` decodes the
  page with the token into `Tool::See`, beside its line and offset; the
  root reads the address's list from that cursor, and its other reads
  afresh. It takes the cursor only where its scope is the one the
  address's read names: the address's own task query, the person's inbox
  needs, the address's task's activity. Any other is an unknown address,
  so a page reads nothing a first page would not, and nothing of another
  project (`ask-temper.md`, 1, *What it never reads*). jig checks it as it
  checks a client's; a page jig answers unknown, as a cursor an index no
  longer serves is (jig's `client/domain/contract/reads.md`, 1.1), says
  `see ADDRESS: not read: that page is gone; see ADDRESS reads the list
  from its start.`, an error.
- **Where the text and the list both go on:** a part's text cut by its
  bound gives `more:` with the next offset and the page it was read from,
  so the next part reads the same page on from that offset; the part that
  ends a page's text, where its list goes on, gives offset 0 and the next
  page. A page's rows are read as they stand at its call: a row that ended
  or moved meanwhile may show twice or not at all, as on a client's page.
- **On every part of a list that goes on,** `more: TOKEN` is the line
  before `see:`, as `ask-temper.md`, 1 places it.

## 3. A page's words

- **A list that goes on** counts its rows `N or more` in its heading, as
  now, and its answer ends with its `more:` line.
- **A page with no rows that goes on** counts them `none on this page`,
  and its only line under its heading is `none on this page; read on with
  more: TOKEN`; never a bare `0 or more`. A page comes back so where jig
  walked to its bound and kept none (jig's `protocol/store/loads.md`, 3),
  or where `goals` leaves out every milestone its page held.
- **A list that ends:** on its first part, its heading counts its rows,
  `none` where it has none; on a part read on from a token, a last line
  before `see:`, `the list ends here.`, and `none on this page` where its
  page holds no row.
- **Words that said the rest was not read** where a token now reads it say
  where it goes on instead: `task N activity`'s `earlier events not read`
  becomes `earlier events: read on with more: TOKEN`.
- **Ended goals are tracked tasks alone:** `goals ended` is read from the
  project's tracked index (jig's `client/domain/contract/reads.md`, 1.1),
  so its pages hold goals and milestones, newest ended first, and only a
  page of milestones alone comes back with none.

## 4. What Ask temper's instructions say of a list

- **`ask.txt`'s *Finding out*** holds one line after `Each answer ends
  with the addresses one level down`: `An answer ending more:, or a list
  saying "or more" or "none on this page", goes on: read on with see more
  TOKEN before you say a thing is not there, or say you read only part.`
- **So a cut answer is never "not found":** a run that stops before a
  list's end says it read part of it and what it read, never that what it
  looked for is not there. `ask.txt` stays within `ask-temper.md`'s 10,240
  bytes.

## 5. Its tests

- **`temper-engine-smith`'s `tests/see_person.rs`:** the person's texts
  from hand-made documents: `goals ended` with rows and a cursor, its
  heading `N or more` and its `more:` line with its page; with no rows and
  a cursor, `none on this page; read on with more: TOKEN`; read on and
  ended, `the list ends here.`, with and without rows; `tasks`, `inbox`,
  `task N activity` and `task N tree`'s two groups the same; `me` and
  `project` naming where their lists go on. Its `tests/see.rs`: the token
  with a page round-trips; a page of a group its address does not list, a
  page that does not decode and an over-long page are unknown, or give no
  token.
- **The root's tests** (`temper-engine-domain`'s `tests/see.rs`,
  `temper-engine-domain-reporting`'s `see/tests.rs`): a page's cursor
  reaches its address's read for its group, and a cursor of another scope
  is refused before any read.
- **The engine's domain world** (`temper/tests/engine/domain`): a project
  with many ended untracked tasks, way pieces of its changes, ending after
  more ended goals than a page: `see goals ended`'s first part lists goals,
  newest ended first; following each `more:` reaches every goal once; the
  last part says the list ends; `task list --project P --tracked --ended`
  lists the same goals on its first page and reads on to `no more`. Its
  fuzzy test of addresses (`ask-temper.md`, 1, *Its tests*) draws pages
  from the tokens it is answered.

## 6. Open questions

- **A first read answered busy** (`ask-temper.md`, 1, *A refusal*): the
  engine already queues a read for the read lane rather than answering it
  busy, and answers busy only past a full queue, at a stop, or where jig
  answers busy for a cause that reading again does not mend: a document
  past its bound, a store load cut or failed, a query out of its bounds
  (jig's `domain/engine/decisions.md`, 1.3). A reader asking again was
  turned down there. What was busy on dev.fabrig.ai at 12:51Z on
  2026-12-06, when chat 36801's `tasks`, `task 36448` and a turn were
  refused, was not read: telling a lasting cause from a passing one would
  need jig to answer them apart.
- **A goal's report headline** is looked for in the first page of the
  project's goal notes (`ask-temper.md`, 1, `goals`), which holds the
  oldest goals' notes, so a recent goal's headline reads `report: not
  read` in a project with many goals. Reading each listed goal's report
  by its own scope would cost a read a row.
