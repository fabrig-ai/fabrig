# Task output logs

2026-12-04, revision 3. Where the output of the processes a task's jobs
run is kept: a third log per task, beside its history and turns logs
(`logs.md`), written as the engine keeps each chunk a worker sends, read
a page at a time, and dropped with the turns (temper's
`draft/hook-output.md`, 4.3 and section 5). What a process's output is,
how it reaches the engine and how a client reads it are that draft's
sections 3, 4.2 and 6; this document is the store's part. Revision 2
follows the draft as it landed: a chunk holds runs of both pipes, an end
says the draft's endings and totals, a place holds what a task's
processes are listed by, and places outlive the log until the task's
record goes. Revision 3 gives a page the span it read and its process as
read, so that a client's cursor goes on from a running process's end
(`../../client/domain/contract/output.md`, 4), and names one
`OutputProcess` for the store and the core.

- **The log** (1): skein-kv's log `2^63 + task`, its places a row per
  process.
- **Records** (2): one value type of the core's family, a process's
  begin, its chunks and gaps, and its end, each at its offset in the
  process's output.
- **Appended in the commit** (3): `Write::Output`, its record framed,
  appended and synced before the commit that moves its process's place.
- **Read** (4): a task's processes from its places alone, and a page of
  one process's records from either end, from a cursor.
- **Dropped** (5): the log with the turns, by `Write::DropTranscript`;
  the places with the task's record, by `Write::DropHistory`.
- **Generations, checkpoints, rehearsals** (6) and **layouts** (7): as
  every task log's.

## 1. The log

- **Named by the task:** a task's output log is skein-kv's log
  `2^63 + task` (`logs::output`), in the store's `logs/` with the
  others (skein's `data/kv.md`, 6.1). Task logs are bound below 2^62: a
  task's history log `2 × task`, its turns log `2 × task + 1` and its
  output log `2^63 + task` exist only for a task below 2^62, so the
  first two lie below 2^63 and the third from 2^63 below 2^63 + 2^62,
  and no two tasks' logs share a number. A commit that would append to
  or drop a log of a task at 2^62 or more fails `Check(Capacity)`
  (`commits.md`, section 1); `Write::DropTranscript` of such a task
  drops no log, as today.
- **Its extent** is skein-kv's row `00 09 <2^63 + task>` under the log
  rule, as every task log's (`logs.md`, 1). A task has an output log
  while that row is there.
- **A place row per process,** the component's own, beside the logs'
  others (`logs.md`, 1), in the component's family at its version, 3.
  It holds where the process's records lie and what a task's processes
  are listed by, so a list reads the map alone, in the step that asks:

```
# 00 0f <task> <attempt> <process>: a process of its task's output log
versioned record OutputPlace {
    first: u64                 # the log offset of its begin record
    end: u64                   # the log offset just past its last record
    length: u64                # its committed length: the output offset past its last chunk or gap
    gaps: u64                  # the output bytes its gaps left out
    label: text 256            # its begin's label
    started: u64               # its begin's time
    ended: option OutputEnd    # its end's fields, once its end is kept
}
record OutputEnd { ending: OutputEnding ended: u64 read: u64 dropped: u64 }
enum OutputEnding { exited: OutputExited, signalled: OutputSignalled, deadline, cancelled }
record OutputExited { code: u8 }
record OutputSignalled { signal: u8 }
```

  The attempt is the task's attempt the process ran in, the process its
  number within that attempt, from 1, each big-endian as the key writer
  spells them, so a task's places sort by attempt, then process. The
  end's declarations are the component's own copies of the core's (2),
  which the vocabulary maps to one type: the component's family is
  outside the registry, so its rows hold none of the core's records
  (`layouts.md`, 1). The row is added at the family's version: no other
  record of it changes, and a build before it keeps `00 0f` rows as any
  key outside its ranges, as the registry's `Order` was added
  (`layouts.md`, 3).
- **The census** names `00 0f` `component.output-places`; the output
  log's extent counts under `component.logs` (`growth.md`, 1.3).

## 2. Records

A record of the output log is one value of the core's family,
`jig-store-core`, beside `TurnRecord`:

```
# A record of a task's output log (protocol/store/output.md, 2).
versioned record OutputRecord { attempt: u64 process: u32 at: u64 part: OutputPart }
enum OutputPart { begin: OutputBegin, chunk: OutputChunk, gap: OutputGap, end: OutputEnd }
# The process started: the application's label for it, and when, in wall milliseconds.
record OutputBegin { label: text 256 started: u64 }
# What the worker read since its last chunk, both pipes in the order read: `bytes` whole, and its runs in order, each a pipe and its length.
record OutputChunk { bytes: bytes 1048576 runs: list 65536 OutputRun }
record OutputRun { pipe: OutputPipe length: u32 }
enum OutputPipe { stdout, stderr }
# Output the worker left out, by its count of bytes.
record OutputGap { bytes: u64 }
# How the process ended and when, and its totals: the bytes it printed and the bytes left out.
record OutputEnd { ending: OutputEnding ended: u64 read: u64 dropped: u64 }
enum OutputEnding { exited: OutputExited, signalled: OutputSignalled, deadline, cancelled }
record OutputExited { code: u8 }
record OutputSignalled { signal: u8 }
```

- **A process's output is one stream:** both pipes' bytes in the order
  the worker read them, each run marked with its pipe. `at` is an offset
  in that stream: a chunk holds the bytes from `at`, its runs' lengths
  adding up to its bytes'; a gap stands for the `bytes` from `at` the
  worker left out (past the head, before the tail, or past its room:
  temper's `draft/hook-output.md`, 3.2 and 4.1). Both move the stream on. A begin is at
  0 and an end at the stream's length, so a reader finds every gap
  stated and no byte twice.
- **A record per chunk,** as the worker sends it (temper's
  `draft/hook-output.md`, 4.3),
  and a process's begin and end records of their own.
- **Its order:** a process's begin first, then its chunks and gaps in
  stream order, then its end; a task's processes' records may lie
  between one another's, each process's in its own order.
- **The core's vocabulary** names them as the codec does, a type per
  declaration (`jig_domain_core_vocabulary`), each but `OutputRecord`
  declared in `jig-domain-link`, which the channel's records carry too
  (`../channel/output.md`, 2): `OutputRecord { attempt,
  process, at, part }`; `OutputPart` with `Begin(OutputBegin)`,
  `Chunk(OutputChunk)`, `Gap(OutputGap)` and `End(OutputEnd)`;
  `OutputBegin { label, started }`; `OutputChunk { bytes, runs }`;
  `OutputRun { pipe, length }`; `OutputPipe`; `OutputGap { bytes }`;
  `OutputEnd { ending, ended, read, dropped }`; and `OutputEnding` with
  `Exited { code }`, `Signalled { signal }`, `Deadline` and
  `Cancelled`. They are mapped to the generated records by the core's
  maps as `TurnRecord` is, and `OutputEnd` by the component's maps too
  (1).
- **Its ceilings:** a chunk at most 1,048,576 bytes in at most 65,536
  runs, a label 256. A record past skein-kv's `Limits::record` fails its
  commit `Check(Encoding)`, as a history record does (`logs.md`, 3);
  the worker's chunk bound lies under both (temper's
  `draft/hook-output.md`, 3.2).

## 3. Appended in the commit

```rust
// jig_protocol_store
pub enum Write {
    // ... as before
    /// A record of a task's output log (protocol/store/output.md, 3).
    Output { task: u64, record: core::OutputRecord },
}
pub enum CommitCheck {
    // ... as before
    /// An output record out of its process's order (protocol/store/output.md, 3).
    Output,
}
```

- **Framed and appended:** the record encoded at the binary's layout,
  its head the binary's id of its value type (7), framed by skein-kv
  (`Store::frame`, compressed) and appended to the task's output log
  (`Op::Append`), placed at `log_end` and past the frames of the commits
  queued before it (skein's `data/kv.md`, 6.2). The commit is answered
  once skein-kv has written and synced the log and then the commit, so a
  record is durable before the commit that moves its place.
- **Its place moves in the same commit:** the component keeps each
  process's place as the commits queued ahead of this one left it,
  reading the row where it holds none, and puts the row once per process
  the commit writes, after its last record:
  - a begin makes the place: `first` and `end` its frame's, `length`
    and `gaps` 0, its `label` and `started`, not ended;
  - a chunk moves `end` past its frame and `length` by its bytes;
  - a gap moves `end`, and `length` and `gaps` by its count;
  - an end moves `end` and sets `ended` to its fields.
- **Checked against the place,** a record out of order failing the
  commit `Check(Output)`, a writer's fault that stops the engine as any
  failed commit does: a begin of a process that has a place, or not at
  0; a chunk, gap or end of a process with no place or one ended, or at
  another offset than its `length`; a chunk with no bytes, a run of
  length 0, or runs whose lengths don't add up to its bytes'; a gap of
  0. The engine keeps only what lands at a process's committed length
  (`../channel/output.md`, 5), so it never writes one.
- **Refused while switching:** an output record during a rehearsal or
  while an upgrade's switch is pending fails `Check(Switching)`, as a
  turn does (`commits.md`, section 1).
- **One log, one way in a commit:** a commit that appends to a task's
  output log and drops it (5) fails `Check(Capacity)`, as one that drops
  a history log and puts one of its keys does (`logs.md`, 3).
- **Bounds:** each output record adds an append, and each process it
  writes a place, to the commit's operations, which its bounds count
  (`Check(Capacity)`, `commits.md`, section 1).

## 4. Read

```rust
// jig_protocol_store
pub enum Request {
    // ... as before
    /// A task's output log (protocol/store/output.md, 4).
    Output { owner: Token, read: OutputRead, rows: u32, bytes: u64 },
}
pub enum OutputRead {
    /// A task's processes, by attempt then process, past `after`.
    Processes { task: u64, after: Option<(u64, u32)> },
    /// One process's records, forwards from its begin or backwards from
    /// its last, or from `after`, a cursor the component gave.
    Page { task: u64, attempt: u64, process: u32, backwards: bool, after: Option<u64> },
}
pub enum Event {
    // ... as before
    Output { owner: Token, answer: OutputAnswer },
}
pub enum OutputAnswer {
    /// `gone`: the task's output log was dropped, its places kept (5).
    Processes { processes: Box<[core::OutputProcess]>, next: Option<(u64, u32)>, gone: bool },
    Records {
        records: Box<[core::OutputRecord]>,
        next: Option<u64>,
        span: (u64, u64),
        process: core::OutputProcess,
    },
    /// The task has no output log: none was written, or it was dropped.
    Gone,
    /// The task has an output log, and no such process.
    Missing,
    /// A record skein-kv cannot give, or one that does not convert or decode.
    Unread,
}
// jig_domain_core_vocabulary, named by the store and the core alike
pub struct OutputProcess {
    pub attempt: u64,
    pub process: u32,
    pub label: Box<str>,
    pub started: u64,
    pub length: u64,
    pub gaps: u64,
    pub end: Option<OutputEnd>,
}
```

- **Processes, from the places alone:** the task's place rows past
  `after`, at most `rows` of them, answered in the step that asks, as a
  get is, reading no log; `next` is the last given, none past the task's
  last place. `gone` says the task's places outlived its output log (5):
  its processes are listed and their output is not read. A task with no
  places answers none.
- **A page of records:** the task's output extent first (1), so a
  dropped log answers `Gone` whatever its places; then forwards from
  `first`, or from `after`, up to `end`; or backwards from `end`, or from
  `after`, down to `first`. The records of the asked process are given,
  at most `rows` of them; other processes' records between them are
  passed over. A page holds its first record whole, and each next one
  while the bytes read, passed over or given, are within `bytes`.
  `next` is, forwards, the end of the last frame read, and backwards,
  its start; none at the process's bounds. Each `ReadLog` asks for one
  record, as a turns log's reader does (`logs.md`, 5).
- **What a page spans, and its process:** `span` is the log's offsets
  the walk covered, in the log's order, whatever it gave or passed over:
  forwards, from where it began, `first` or `after`, to where it
  stopped; backwards, from where it stopped to where it began, `end` or
  `after`. It is given at the process's bounds too, so a reader at a
  running process's end holds where its next record will lie past. A
  walk that read nothing spans its start alone. `process` is the place
  the page was read against, as `Processes` lists it: the page holds no
  record past it, so its `length` and `end` say what lay past the page
  as it was read.
- **Never past what is committed:** a place row and an extent are the
  map's, durable as the read is asked.
- **Current bytes only:** each record passes the read edge, converted
  at its layout as a turns log's record is (7), then decoded.
- **One read at a time,** commits waiting behind it, as behind a
  transcript read (`transcripts.md`, 6).

## 5. Dropped

- **The log with the turns:** `Write::DropTranscript { task }` drops
  the task's output log (`Op::Drop`) with its turns log and any
  transcript file (`logs.md`, 5): at the turns stage,
  `retention.turns_ms` after the task ended (`retention.md`, 6.1), again
  harmlessly at the record stage, and at a deleted project's task's
  erasure and a forgotten task's remains (`growth.md`, 1.1;
  `retention.md`, 6.4), which drop its transcript. No stage and no write
  of the core's is added.
- **The places with the task's record:** a task whose output was
  dropped keeps its processes listed while its record stays (temper's
  `draft/hook-output.md`, section 5), so its places stay past the log's
  drop.
  `Write::DropHistory { task }`, which goes with the record's last
  decision (`logs.md`, 9), makes them orphans: the drop queues the task,
  each later commit erases up to `Limits::orphan_erases` of the
  component's orphan rows, these among them, as a turns log's attempts'
  rows go (`transcripts.md`, 5), and the open queues again each task
  whose `00 0f` rows outlive its history place row (`00 0a <task>`,
  `logs.md`, 1). A task with output always has that row: its attempt
  is a history row (`logs.md`, 2) put before any process of the attempt
  runs.
- **A read after the drop:** a page answers `Gone`, and the task's
  processes are listed with `gone` (4).

## 6. Generations, checkpoints and rehearsals

- **Linked into a new generation** and **copied by a rehearsal** as
  every log in `logs/` is (`logs.md`, 7): the copy walks the directory
  and names no log by number.
- **A checkpoint copies** each output log up to its extent: a live job
  may append to it while the checkpoint runs, and nothing at C says
  which jobs have ended (`checkpoints.md`, 4.3).
- **A rehearsal decodes** each output log's records, every log whose
  extent row lies in `[2^63, 2^63 + 2^62)`, forwards to its extent, as
  generic values of their layouts' texts from the `OutputRecord` root,
  as it decodes a turns log's (`opening-rehearsal.md`, 1;
  `transcripts.md`, 6).

## 7. Layouts

- **A value type of its own** with no key range, as a transcript
  frame's body is (`layouts.md`, 1): jig's set declares it on its core
  family as `KeptFamily.output`, `Some(Frames { root: "OutputRecord",
  number: 10 })`, its value type's root and number
  (`opening-owners.md`, 1). Admission refuses, `Set`, an `output` in
  another owner's set than jig's or on two of its families, a root that
  is not a versioned record of the family's `current`, or a number one
  of the family's value types, retired ones or frames' already has.
- **Its heads:** a record's first two bytes are its layout's id,
  written as the binary's and mapped back as it is read, by the frames'
  edge (`transcripts.md`, 6): a kept id has its family's version written
  in its place, a planned one is converted by its plan, and an id with
  no row, or a value its plan refuses, is `Unread`.
- **Held while any log may hold it:** every layout of it is held, since
  no census counts a log; none retires; none settles; one with no plan
  refuses the open, so a change to it is one a plan derives; a later
  one is planned in Read mode (`logs.md`, 8).

## 8. Tests

Focused unless named fuzzy.

- **Step tests, in `jig-protocol-store`:** each record kind's bytes both
  ways against golden bytes kept beside the history record's
  (`src/tests/golden/`), its head the binary's id; the log numbers at
  and past 2^62, and a commit refused `Capacity` there; a commit of
  several processes' records appending to the output log and putting
  each place once; each out-of-order record failing `Check(Output)`; an
  append and a drop in one commit failing `Capacity`; both reads, a page
  passing over another process's records, a cursor continuing in each
  direction, each page's span and process, a page at a running
  process's end spanning that end, and a page from it after a later
  record holding that record alone, a page of a task without a log `Gone`, of an unknown
  process `Missing`; a record at a fixture's older layout converted as
  it is read, an unknown id `Unread`; `DropTranscript` dropping the log,
  a page after it `Gone` and the processes listed `gone`;
  `DropHistory` sweeping the places, after a reopen too; the first
  commit registering the record's layout; admission refusing a bad
  `output`.
- **The store's world,** `jig-store-world`: commits with output records
  of several processes, crashed at every file operation, the referee
  finding each process's records and place as the acknowledged commits
  left them; a fuzzy sweep interleaving output with history, turns and
  crashes; a new generation's output log linked and read from both up
  to each extent; a rehearsal's copy, its decode of the log's records,
  and a going back; the turns stage's drop, `DropTranscript` as
  retention writes it, after which a page answers `Gone`.
- **The core's world** (`jig/tests/core`), once the engine writes
  output (temper's `draft/hook-output.md`, 4.2): a job ended past the
  turns horizon loses its output log, its processes still listed
  `gone` until its record goes (`retention.md`, 10).

## 9. Open questions

- **A process's records by offset:** a page from the middle of a long
  output walks from its first record or its last; a seek to an output
  offset would need an index of offsets to frames, as a history log's
  read would (`logs.md`, 11).
- **Interleaved processes:** a page passes over the records of a
  process running beside its own; were a job's processes to run side by
  side often, a log per process would read without passing over.
