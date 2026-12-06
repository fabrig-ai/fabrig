# Ended work, listed whatever its way

Draft, 2026-12-06, from a session with the user that day, whose
decisions it records, revised after one review round the same day. The
user asked for a page listing a project's work, ended pieces too,
reached from Home's Work tile, and asked whether the limit that keeps
ended tasks off the Tasks page (2026-12-05: the store has no index for
them) holds for work too. It holds in part, and for a reason the user
called out: whether a piece of work can be found in its project once it
has ended depends on what its way's first recipe runs, so the store's
lists know the kind of work after all. Ways are the project's to define
(`../domain/ways/README.md`), and so is the work they start: what keeps
and lists ended work must know nothing of its kind.

## 1. What there is today

- **A work root** is jig's: a task whose record's `work` is its own
  number, `work != 0 && work == number`, set when it was made from its
  recipes (`jig/docs/design/domain/tasks/recipes.md`, 3). It is not the
  record's `root`, which is its requester tree's. A work started beneath
  a task has its own number, and a task moved to a party keeps its work
  (`jig/docs/design/domain/tasks/recipes.md`, 3). The root keeps its
  own recipe and its recipe set's `name`, `shown`, `source` and
  `revision` past the work (`jig/docs/design/domain/tasks/recipes.md`,
  3 and 8). A summary keeps `work` and the names too (jig-domain-tasks,
  `src/summary.rs`, `TaskSummary`).
- **A piece of work** is temper's: a work root whose recipes are a
  way's, a chat excluded, since a chat's recipe set is its own
  (`../client/pages/work.md`, 1, *What goes where*).
- **Live pieces** are found by a task query with `work_roots` on: its
  live group scans the live tasks, whatever their kind
  (`jig/docs/design/client/domain/contract/reads.md`, 1.1). Home's
  Dashboard lists them as In flight (`../client/pages/work.md`, 1).
- **The recent landing view,** Home's Landed, is a row per landed
  change, from the landing log and the repositories' recent history,
  with its work root when it has one. Home keeps each piece's newest
  landing, or the change itself where it names no work, over the
  current hour and the 23 before it; the read behind it is cut to 26
  hours and a row bound (`../client/forge/records.md`, 9,
  `landed_default`; `../client/pages/work.md`, 1). A landing can show
  while its piece is still in flight. It is a view of landings, not of
  ended work.
- **Ended tasks** are found through the store's ended indexes
  (`jig/docs/design/protocol/store/loads.md`, 4): *ended by requester*,
  `(party, label, ended at reversed, task)`, for every task a party
  requested, listed or not; and *ended by project*, `(project, label,
  ended at reversed, task)`, only for a task flagged *listed*. A
  requester task's or a parent's query reads its ended delegates. The
  `work_roots` key "gives the ended group no new index"
  (`jig/docs/design/client/domain/contract/reads.md`, 1.1): a project's
  ended pieces are the listed ones, scanned label by label and filtered.
  Goals reads the goal label over the listed index with its tracking
  filter; a person's ended chats, their requester index with the chat
  label.
- **Where `listed` and the label come from** (temper-engine-domain-ways,
  `src/resolving/template.rs`, at main 2f78bdf42f): a recipe's template
  takes its shape's flags and label, the stock templates' from before
  ways (`flags: shape.flags`, `label: shape.label`); a conversation is
  made listed; and a recipe whose executor is a change gets
  `Flags::PLAIN` and label 0. So a goal-shaped or milestone-shaped
  start is listed, and a change-rooted start, the stock `change` way's
  among them, is not: once ended, it is absent from its project's
  listed index, and reachable only through its requester's or its
  parent's.
- **The order:** the listed index serves label first, latest ended first
  within a label. Merging its labels by time would still miss the
  unlisted roots, and the labels are the stock templates', not the
  ways'.

## 2. One index of ended work roots, by project

- **jig keeps it, whatever the work's kind:** *ended work by project*,
  key `(project, ended at reversed, task)`, a row for every task that
  is a work root, put in the decision that ends it, as the other ended
  indexes are (`jig/docs/design/protocol/store/loads.md`, 4). The
  decision has the record, and the record says whether it is a root;
  no way, executor, template, label or flag is read to index it, and a
  way the project writes tomorrow is listed the day it ends. Equal end
  times order by task number, ascending.
- **Ended means the root task ended,** even while a member detached from
  it still runs; the work's own record stays until its last member ends
  (`jig/docs/design/domain/tasks/recipes.md`, 3, *Made with the root*).
- **Retention:** the row stays through the stage that shrinks a full
  record to its summary, as the other ended rows do, and is erased on
  the summary's final expiry, on a forget once read, and with its
  project's erasure (`jig/docs/design/protocol/store/retention.md`;
  `jig/docs/design/protocol/store/growth.md`, 1.1). The forget once
  read runs from a cached result that names no work: it erases the key
  `(project, ended at, task)` it already holds, whether or not a row is
  there. The ending decision's and the erasures' write and byte bounds
  count the one more row (`jig/docs/design/protocol/store/records.md`).
- **`listed` and labels stay** for what reads by them today: Goals, a
  person's own chats. They no longer decide what a list of work holds.
  The change start's `Flags::PLAIN` and label 0 stay too: a
  change-rooted piece is no goal, and Goals shouldn't list it.

## 3. The task query's ended group

- **Which index:** the order of choice stays: a requester party; a
  requester task or a parent; a project. In the project branch alone,
  after the phase, requester and parent checks, a query with
  `work_roots` on takes the new index. A phase that leaves out ended
  tasks has no ended group, as today. Every other key filters its pages
  as a key beyond a prefix does today, and a page so filtered may come
  back cut, saying so, even empty
  (`jig/docs/design/client/domain/contract/reads.md`, 1.1).
- **Its order is ended at, latest first,** then task number, across
  every way, whatever order the query asks for its live group.
- **The names kept are not required:** a root that ended after works
  existed but before roots kept their recipe names has a row and reads
  with no way's name; a page shows it with a neutral tag. The
  `work_roots` filter of an ended row asks only `work == number`.
- **Its cursor** continues after the last key it examined, in the new
  index and the project, an empty cut page included. A `work_roots`
  cursor written against the listed index can't keep its place in the
  new order: it is refused, and the client starts again at its first
  page.
- **Its mark:** a new ended mark for the project's work roots, moved by
  each row's put and erasure, unlisted roots included, so an open page
  sees a change-rooted piece end. The names shown on an ended root
  changing still moves it, as today.
- **No wire version moves:** the query's keys and the cursor's envelope
  are those it has. What changes is which index serves one combination,
  what its cursor's key means, and the order of its ended group.

## 4. The store, and upgrades

- **A new family in the tasks child:** a fresh key tag, a census entry
  (`jig/docs/design/protocol/store/keys.md`, 1.4), a stable value-type
  number and its registered range, loaded on demand, with the other
  indexes. The tasks child's `Work` range today runs to the end of its
  range (jig-protocol-store, `src/owner_set.rs`), and is narrowed for
  it. The family's version and the owners' levels don't move; the
  layout registers at the open as any new one does
  (`jig/docs/design/protocol/store/layouts.md`, 5.5).
- **A job at open** (`jig/docs/design/protocol/store/jobs.md`), the
  tasks child's, named once and never reused, separate from any layout
  conversion, fills the index for the roots that ended before the build
  that brings it. Full ended records live in the tasks' history logs,
  which a job doesn't read (`jig/docs/design/protocol/store/logs.md`);
  their summaries are in the map, and each has its number, `work`,
  project and end time. So the job walks the summaries and writes a row
  for each root in a project still open; then walks retention's
  *Forgotten* range (`jig/docs/design/protocol/store/retention.md`) and
  erases the row of each task there, whose summary may stay until
  retention's next pass. A task of no work, `work == 0`, gets no row.
- **Its cost** is one walk of the summaries and one of the forgotten
  range, with a bounded read for each, and the rows written, in the
  job's pages, once per store. A fresh store has no summaries, and the
  job has nothing to do.
- **Between builds:** engine, workers and clients exchange nothing new
  (3), so the previous build's peers talk to this one as before. The
  first goal checks that the build opens the store dev.fabrig.ai runs
  and serves its peers. A store this build has written rows of the new
  family in is refused by the previous build, as any value type it
  doesn't declare (`jig/docs/design/protocol/store/layouts.md`, 5.3).

## 5. The page

- **Its own address:** a project's Work page. Home's Work tile becomes a
  link to it; today it is a readout (`../client/pages/home.md`, 1.1,
  *Its tiles*).
- **In flight,** as the Dashboard shows it, with the same reads, then
  **Ended**, newest first: each piece's way tag, its title, its
  outcome's mark and word, and its age since it ended, in Work's line
  look (`../client/pages/work.md`, 1, *A line in flight*). Its first page
  is asked in the page's opening batch, and "Show more" stays while its
  cursor has more, after an empty cut page too.
- **The outcome's word:** jig gives done, failed and cancelled. A piece
  is *landed* where its retained result says so; else
  *done*; *failed*; and *closed* for cancelled. A goal's page already
  calls a delegate change that ended done *landed*
  (temper-client-domain-pages, `src/pages/goal.rs`, `line`); the
  Work page takes the same reading from a change-rooted piece's
  result.
- **Moving:** on the ended mark's change, the page reads Ended again
  from its first page, as the goals' and chats' lists do
  (`../client/forge/parts.md`, 6), and a task in both groups shows once, its live
  row winning while it ends.
- **A row** opens the piece's page while its record is whole. Once
  retention has shrunk it to a summary, a task's page answers it's gone,
  so the row shows what the summary keeps (title, outcome, when) and
  opens nothing.
- **Its look is drawn first,** from a recorded Home, and the user sees
  it before its goal starts, as for every look.
- **The terminal:** its launchpad's Status tab, which reads work today,
  gets the same Ended list, after the web's look is settled.

## 6. Not here

- **Ended tasks that are no work root** on the Tasks page (the
  2026-12-05 question): this index lists roots alone, whatever runs
  them. They stay deferred by the user.
- **Ended work across projects,** filtered by outcome, or by a way's
  parameters: still not served (`jig/docs/design/client/domain/contract/reads.md`,
  1.1, *What it does not serve*).
- **The recent landing view** stays Home's: the Work page's Ended list
  reads the index, not the landing log.

## 7. Tests

- **jig's tasks child, in its world:** every ended root gets one row,
  whatever its executor (agent, gathering, change, person), its flags
  and its label; a non-root gets none; a work started beneath a task, a
  root moved to a party, and a root ending before a detached member
  each get theirs; rows read newest first across them, equal end times
  by number; the row stays through the shrink to a summary and goes at
  final expiry, at a forget once read (an absent row included) and with
  its project.
- **The job:** over a store holding a root with its full record in a
  log, a root with only its summary, a forgotten root whose summary
  stays, a root with no names kept and a task of no work, it writes the
  first, the second and the fourth, and nothing for the others.
- **The task query:** `work_roots` with a project serves the new index,
  one cursor, newest first; a label filters it; a cut empty page
  continues; an old cursor is refused; an unlisted root's ending moves
  the mark; the other key combinations keep their indexes.
- **temper:** a project with a goal, a milestone, a stock `change` start
  and a project-defined way whose start recipe is a change, all ended,
  lists all four on the Work page, newest first, and a chat is not
  listed.

## 8. How it lands

Two goals, the second after the first and after the user has seen the
page's look:

1. **The index, its job and the query,** in jig, with temper's engine
   passing nothing new: the store's family, its retention, the job, the
   query's choice of index, its cursor and its mark, and their tests;
   `jig/docs/design/protocol/store/loads.md`, 4,
   `jig/docs/design/protocol/store/keys.md`, 1.4,
   `jig/docs/design/protocol/store/retention.md`,
   `jig/docs/design/protocol/store/jobs.md` and
   `jig/docs/design/client/domain/contract/reads.md`, 1.1 rewritten in
   the same commit.
2. **The Work page,** web, then the terminal's Status tab: Home's Work
   tile a link, the page as in 5; `../client/pages/work.md` and
   `../client/pages/home.md` rewritten.
