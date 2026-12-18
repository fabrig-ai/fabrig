Contract: a task's history, turns and output logs in jig's store, their numbers, records, places, and how they are written, read, dropped and carried across generations; old stores, checkpoints and the previous and next releases of jig read them.

# The store: task logs

A task's history is kept not in the map but in skein-kv's payload logs
(skein's kv store,
[`skein/docs/design/data/README.md`](../../../../../skein/docs/design/data/README.md)),
in the store's generation, compressed, read when asked and dropped whole.
The map holds state: live work, indexes, summaries, and a few rows per
task saying where its logs are. `jig-protocol-store` builds it: `logs.rs`,
`logs/record.rs` and `logs/write.rs` (history records), `output.rs` and
`output/` (output logs), `view.rs` and `view/` (reading through a view),
and `transcripts/log.rs` (turns). The places are the component's
`HistoryLog`, `TurnLog`, `LogAttempt` and `OutputPlace` in
`jig/crates/jig-protocol-store-families/schema/component-v3.schema`; an
output record is the core's `OutputRecord` in
`jig/crates/jig-protocol-store-core/schema/core-v6.schema`.

## Three logs per task

- **Numbered by the task:** its history log is skein-kv's log
  `2 × task`, its turns log `2 × task + 1`, its output log
  `2^63 + task`, all in the store's `logs/`. A task number of 2^62 or
  more has no log, so no two logs share a number; a commit that would
  write or drop such a task's log fails `Check(Capacity)`.
- **Their extents** are skein-kv's rows under the log rule the component
  gives its store at every open, prefix `00 09`: `00 09 <log>`, the
  log's number big-endian, holds its length. The component never writes
  them; their presence is how it knows a task has a log. The secrets'
  store has no log rule.
- **Their places,** the component's rows ([`keys.md`](keys.md)):
  - `00 0a <task>`, `HistoryLog { record }`: the start of the frame
    holding the task's ended record, while it has one; every task with a
    history log has this row;
  - `00 0b <task>`, `TurnLog { window }`: the start of its current
    window's first turn;
  - `00 0c <task> <attempt>`, `LogAttempt { first }`: an attempt's first
    turn in the turns log;
  - `00 0f <task> <attempt> <process>`, `OutputPlace`: a process of its
    task's output log (below).

## What the history log holds

A **log-held key** is a key of these families, its task the first field
after the family's tag:

| Family | Key | Range |
|---|---|---|
| `core.terminals` | task, attempt | `01 00 05` |
| `core.proposal-decisions`, a task's proposals | task proposer, proposal | `01 00 06 00` |
| `core.escalation-decisions` | task, revision | `01 00 07` |
| `tasks.ended`, an ended task's full record | task | `01 01 06` |
| `tasks.history` | task, revision | `01 01 09` |
| `tasks.milestones`, retired, which no writer puts | task | `01 01 0a` |
| `tasks.activity` | task, position | `01 01 0b` |
| `tasks.attempts` | task, attempt | `01 01 16` |
| `tasks.holds` | task, position | `01 01 17` |

`keys::logged(key)` names the task whose history log holds a key, none
for a key the map holds. Everything else stays in the map: a person's
proposals and their decisions, past funding periods, parties' updates,
the summaries, retention's rows, every index, and the application's
records.

## A history record

One commit's rows of one task, format 1, big-endian:

| Field | Bytes |
|---|---|
| format, 1 | 1 |
| then each row, in strictly increasing key order: its key's length | 2 |
| its key, the map's key whole | as long |
| kind: 1 put, 2 erase | 1 |
| for a put: its value's length, then its value | 4, as long |

The value is as the map would hold it, its head the binary's layout id
([`layouts.md`](layouts.md)). A record holds at least one row; a format
past 1, an unknown kind or rows out of order is a record the component
cannot read.

- **Appended in the commit:** after a commit's writes become operations,
  its log-held keys are taken out, grouped by task, each task's written
  as one record, framed by skein-kv (compressed) and appended to the
  task's history log. The commit is answered once skein-kv has written
  and synced the log and then the commit. A record past skein-kv's
  record bound fails the commit `Check(Encoding)`.
- **The map and a log never hold one key:** where the map holds a
  log-held key the commit writes, the commit also erases it from the
  map.
- **The ended record's place:** a record that puts the task's
  `tasks.ended` key puts `HistoryLog { record }` at that frame's start;
  one that erases it puts `record` none; a task's first record with
  neither puts `record` none.
- **An erase of a log-held key** erases the map's row where it holds
  one, and is an erase row in the task's record where the task has a
  history log, so the rows before it no longer hold the key.
- **`Write::DropHistory { task }`** drops the history log and erases its
  `00 0a` row; the task's output places become orphans. A commit that
  drops a log and puts one of its keys fails `Check(Capacity)`.
- **Every commit routes so,** a job's pages' and an empty store's first
  included: every store at the floor keeps its history in task logs.

## Read through a view

Every read over the map (a restart's page, a load, a party's read and its
joins, a get, the erasure's pages) reads through a view: the map, and the
rows of task logs this read has fetched.

- **A miss:** a log-held key whose task has a history log this read has
  not fetched answers missing; the run goes on to name every task it
  misses.
- **A fetch** reads the task's history log forwards to its extent, a page
  of records at a time, keeping the newest record's row for each key the
  run asked, an erase removing it. A get of `tasks.ended` reads the one
  frame `HistoryLog.record` names. Fetched values pass the read edge as
  the map's do.
- **Run again** with the fetched rows, until a run misses nothing; each
  round fetches more than those before it, so a read ends within its
  join bound. Commits wait while a read fetches.
- **Bounded** by the component's fetch bytes: past it a party's read
  answers an empty page with no continuation, a restore page is refused
  `RowPastPage`, a get or load corrupt. A frame the log cannot give
  fails the read as a row that does not decode; a restore page's failed
  fetch is refused at the task's `00 0a` row with a cause saying which
  check failed.

## Turns

- **A task with no transcript place** (`00 01 <task>`) appends each turn
  to its turns log: the record a transcript frame's body
  ([`transcripts.md`](transcripts.md)), framed by skein-kv, compressed,
  in its commit; `TurnLog { window }` moves to a turn that opens a window,
  and `LogAttempt { first }` is put where its attempt has none.
- **A task with a transcript file keeps writing it** until it ends; no
  file is converted.
- **Read as a file's frames are,** every read kind of a transcript
  walking the records from their places, one record per demand; a record
  past a page's room is read whole alone, its fields kept and its bytes
  left out. A turns log needs no cut at open: skein-kv's extent leaves a
  torn tail as garbage.
- **`Write::DropTranscript { task }`** drops the transcript file, the
  turns log with its `00 0b` row, and the output log; the attempts'
  `00 0c` rows are orphans erased in later commits.

## Output logs

A task's output log holds the output of the processes its jobs run, as
the engine keeps each chunk a worker sends.

- **Its records** are the core's `OutputRecord { attempt, process, at,
  part }`, its part a process's begin (its label, at most 256 bytes, and
  its start in wall milliseconds), a chunk (at most 1,048,576 bytes in at
  most 65,536 runs, each run a pipe, stdout or stderr, and its length),
  a gap (output the worker left out, by its count) or its end (how it
  ended, exited with a code, signalled, deadline or cancelled; when; the
  bytes read and dropped). A process's output is one stream, both pipes
  in the order read; `at` is an offset in it, a begin at 0 and an end at
  the stream's length, so every gap is stated and no byte read twice.
  A process's records are in order (begin, its chunks and gaps, end);
  processes' records may interleave.
- **Its place,** `OutputPlace` at `00 0f <task> <attempt> <process>`
  (the process numbered from 1 within its attempt): the log offsets of
  its begin and just past its last record, its committed length, the
  bytes its gaps left out, its label, its start, and its end once kept.
  A list of a task's processes reads the places alone. The row was added
  at the component's version 3; a build before it keeps `00 0f` rows as
  any key outside its ranges.
- **Appended in the commit** (`Write::Output`): framed by skein-kv and
  appended, durable before the commit that moves its place; the place is
  put once per process the commit writes. A record out of its process's
  order fails the commit `Check(Output)`: a begin of a process with a
  place or not at 0; a chunk, gap or end with no place, after its end,
  or at another offset than its length; an empty chunk, a run of
  length 0, runs not adding up to the chunk's bytes, a gap of 0. During
  a rehearsal or a pending switch it fails `Check(Switching)`; a commit
  that appends to and drops one log fails `Check(Capacity)`.
- **Read** a page at a time from either end or a cursor the component
  gave, never past what is committed, each record converted at its
  layout; a dropped log answers `Gone`, an unknown process `Missing`, a
  record that cannot be read or converted `Unread`.
- **Dropped** with the turns by `Write::DropTranscript`; its places stay
  while the task's record does, listing its processes as gone, and go as
  orphans after `Write::DropHistory`. An open queues again each task
  whose `00 0f` rows outlive its `00 0a` row.

## Generations and checkpoints

- **Linked into a new generation:** `logs/` and each directory in it
  made in `A + 1`'s `store/`, each log file given a second name, each
  directory synced after its links ([`opening.md`](opening.md)). A shared
  log stays readable from `A` up to `A`'s extent, since `A + 1` appends
  only past it and `A` reads what lies past its extent as garbage.
- **A rehearsal copies them** file by file. A generation dropped or a
  stray removed takes its `logs/`; a file another generation names
  stays.
- **A checkpoint** links an ended task's turns log and copies every
  other log up to its extent ([`checkpoints.md`](checkpoints.md)).

## Layouts

A value in a log keeps the layout it was written at and is converted as
it is read. The history log's values are their families' value types;
the output record is a value type of its own with no key range, jig's
core family's `output` (number 10). None of these layouts retires by the
census, which counts the map alone; the open's check takes each as held,
so one with no plan to the binary's refuses the open, and a change to a
log-held value type is one a plan derives. A later layout is planned in
Read mode: no record of a log is written again, and settling puts none.
