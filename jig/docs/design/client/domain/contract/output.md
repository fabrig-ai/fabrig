# The client and the engine: a task's output

Provisional, 2026-12-04. How a client lists the processes a task's jobs
ran, reads a process's output a page at a time, and follows a running
one: temper's `draft/hook-output.md`, 6.1 and 6.2, for jig. The output
is kept in the task's output log (`../../../protocol/store/output.md`)
as the engine keeps each record a worker sends
(`../../../protocol/channel/output.md`, 5); what a client shows of it is
the application's (that draft's 6.3). What a client follows live is
what is kept: the output has no stream of its own.

## 1. In one page

- **Where its output has reached** (2): a task's document carries its
  run's output frontier: the process the engine last kept a record of,
  that process's committed length, and whether its end is kept. Each
  record kept moves it, and marks the task's own watches alone.
- **Its processes** (3): a read, `processes{n}`, lists each attempt's
  processes by attempt then process, a page at a time: label, start,
  length, gaps, and end once it has one, from the output log's places,
  reading no output.
- **A page of a process's output** (4): a read, `output{n, attempt,
  process, from}`, gives a page of its records forwards from its begin,
  backwards from its end, or from a cursor either way, with the process
  as the read found it and a cursor on each side.
- **Following** (5): a watcher of the task reads on from its cursor
  whenever the frontier passes it. A slow client reads more at a time,
  one that lost its link goes on from its cursor, one that opened late
  reads from the begin; each record is read once.
- **Access** (3, 4): a task's activity's (`reads.md`, section 1).
- **On the wire** (6): jig's client wire and the engine's cursor, their
  records appended.

## 2. Where its output has reached

- **`output`, a field of the task's document** (`documents.md`, 1):
  `Option<OutputFrontier>`, `OutputFrontier { attempt: u64, process:
  u32, length: u64, ended: bool }`: the attempt of the task's run proof,
  the process of the last output record the engine kept of that attempt,
  that process's committed length (the offset past its last chunk or
  gap), and whether its end is kept. It is the run proof's `output`
  (`../../../protocol/channel/output.md`, 5) with the proof's attempt,
  read from the engine's live state as the rest of the document is, so
  it costs no load. None where the task holds no run proof, or its proof
  has kept no process (no record kept, or only a first record that did
  not follow): a task never claimed, an ended task, and every retained
  document.
- **A frontier, not the list:** the draft has the document list each
  attempt's processes (temper's `draft/hook-output.md`, 6.1). The engine
  makes a live document from its memory, which holds a task's run proof
  and none of its places, and a job's processes across its retries, a
  prepare's members among them, can outgrow a document's bounds. So the
  list is a read of its own (3), paged, and the document carries what
  moves with each chunk. A process's label, start, gaps and end reach the
  client by that read, or with a page (4).
- **It moves with each record written:** a begin moves `process` and
  sets `length` to 0 and `ended` false; a chunk or a gap moves `length`;
  an end sets `ended`. A copy, or a record that does not follow, moves
  only the proof's number (`../../../protocol/channel/output.md`, 5),
  which the frontier leaves out, so the document stays equal and is not
  sent (`watches.md`, 1.2).
- **It marks its task's watches alone:** the decision that writes an
  output record marks every `task{n}` watch of its task (`watches.md`,
  1.2), and no tree, chip, task query, inbox or summary, none of which
  carries a frontier. A job printing steadily marks its task about once
  per `output.flush_ms`, and each watcher has at most one document in
  flight, so a slow one is sent fewer.
- **Claims and endings** move it as they move the run proof: a new
  claim's proof has kept no output, and the task's ending erases its
  proof, so an ended task's document has none. Each changes the task,
  so its document is sent as for any change.

## 3. Its processes

- **`processes{n, after}`:** the task's processes, by attempt then
  process, past `after`, a cursor a page of this read gave, at most
  `documents.rows` of them. Each is an `OutputProcess { attempt,
  process, label, started, length, gaps, end }`, `end` an `OutputEnd`
  once its end is kept: what the process's place holds, read from the
  store's map alone (`../../../protocol/store/output.md`, 1 and 4).
- **Its page:** `ProcessPage { processes, after: Option<Cursor>, gone:
  bool }`. `after` goes on past the last given, none past the task's
  last process. `gone` says the task's output log was dropped
  (`../../../protocol/store/output.md`, 5): its processes are listed and
  their output answers gone (4). A task with no output answers an empty
  page.
- **As committed:** the list is the store's, durable as it is read, and
  the answer is held until the commits before it are durable, as every
  read's is (`reads.md`, section 1). So a read made after a document is
  delivered lists the process that document's frontier names.

## 4. A page of a process's output

- **`output{n, attempt, process, from}`:** a page of one process's
  records, `from` one of `OutputFrom`:
  - `Start`: forwards from its begin;
  - `End`: backwards from its last committed record, for a long
    output's last page first;
  - `After(cursor)`: forwards from a page's `after`;
  - `Before(cursor)`: backwards from a page's `before`.
- **Its records** are the output log's (`../../../protocol/store/output.md`,
  2): a begin, chunks and gaps each at its offset in the process's
  output, and an end. A page gives them in stream order whichever way
  it was read: at most `documents.rows` records, the first whole and each
  next while the read's byte budget allows, as the store reads a page
  (`../../../protocol/store/output.md`, 4; `../../../protocol/store/loads.md`, 3).
- **Its page:** `OutputPage { process: OutputProcess, records, before:
  Option<Cursor>, after: Cursor }`:
  - `process`: the process's place as the read found it (3). The page
    holds no record past it, so its `length` and `end` say what lay past
    the page as it was read;
  - `before`: where a backwards read goes on; none where the page holds
    the process's begin;
  - `after`: where a forwards read goes on, always given: where a
    forwards read stopped, or where a backwards one began. At a running
    process's committed end it is the cursor a follower reads on from
    (5), and a read from it before anything follows answers an empty
    page with the same `after`.
- **A cursor** names the task, the attempt, the process and an offset in
  the task's output log, taken from the page's span
  (`../../../protocol/store/output.md`, 4). It is the engine's, opaque to
  the client (`../../../protocol/client/README.md`, section 4), goes on in
  either direction, and stays good while the log is kept, across the
  engine's restarts and the client's links: it names a place in a log
  that only grows. One naming another task, attempt or process, or given
  by another read, is answered malformed, as a waits read's is
  (`reads.md`, 1.2).
- **What is read is committed:** the place and the log's records are
  the store's, durable as they are read, and the answer is held as every
  read's. So a page read after a document is delivered holds every
  record that document's frontier counts.
- **Its refusals:**
  - *unknown,* where the task is not there or the party may not see it,
    or the task has an output log and no such process;
  - *gone,* where the task has no output log: dropped with its turns or
    with the task (`../../../protocol/store/output.md`, 5), or never
    written, when its processes read lists none;
  - *malformed,* where the cursor is not this process's, or a record
    cannot be read whole (the store's `Unread`), or the answer cannot be
    encoded within the wire's bounds (`reads.md`, section 1);
  - *busy,* as any read.
- **Access, a task's activity's** (`reads.md`, section 1), for both
  reads: a party with a role in the task's project, the project open,
  reads a live task's output and an ended one's alike; any other's read
  is unknown, as is one of a deleted project's task (`reads.md`, section
  1). An ended task's access is judged on its retained record, read
  durably, as a turn read's owner is.

## 5. Following

- **No stream of its own** (temper's `draft/hook-output.md`, 6.2): a
  client follows a running process by watching its task. It holds, for
  the process it shows, its last page's `after` and the offset past its
  last record; when a delivery's frontier names that process at a
  greater length, or ended while it holds no end record, it reads on
  from `after`, and reads again while the page's `process` says more was
  committed than its records reached.
- **A later process:** a frontier naming a later process or attempt says
  the one shown has ended or ended with its worker, since a job runs its
  processes one after another (`../../../protocol/channel/output.md`, 3).
  The client reads the rest of the one shown, and the later one from its
  `Start`, listing the processes again to name it.
- **A slow client** is sent fewer documents and reads more at each
  (`watches.md`, 1.2), never with a gap, since each read starts where the
  last stopped.
- **One that lost its link** opens its watch again (`../client/watches.md`,
  1) and reads on from the cursor it holds.
- **One that opened late** reads from `Start` and follows from there, or
  from `End` backwards for the last page first, following from that
  page's `after` and reading earlier pages from `before` as asked.
- **What it sees is what is kept:** about `output.flush_ms` behind the
  process, each record once. A process with no end ended with its worker
  (temper's `draft/hook-output.md`, 3.1); its frontier stays unended until
  a later claim or the task's ending moves it, and its attempt's line
  says how the attempt ended (`reads.md`, section 1).
- **Following ends** at a page holding the process's end, or with the
  task: an ended task's document has no frontier, and its output is read,
  not followed.

## 6. On the wire

- **jig's client wire** (`../../../protocol/client/wire.md`) gains, each
  appended at the family's version, a layout a plan derives:

  ```
  record ReadProcesses { task: u64 after: option Cursor }
  enum OutputFrom { start, end, after: Cursor, before: Cursor }
  record ReadOutput { task: u64 attempt: u64 process: u32 from: OutputFrom }
  record OutputExited { code: u8 }
  record OutputSignalled { signal: u8 }
  enum OutputEnding { exited: OutputExited, signalled: OutputSignalled, deadline, cancelled }
  record OutputEnd { ending: OutputEnding ended: u64 read: u64 dropped: u64 }
  record OutputProcess { attempt: u64 process: u32 label: text 256 started: u64 length: u64 gaps: u64 end: option OutputEnd }
  record ProcessPage { processes: list ROWS OutputProcess after: option Cursor gone: bool }
  enum OutputPipe { stdout, stderr }
  record OutputRun { pipe: OutputPipe length: u32 }
  record OutputBegin { label: text 256 started: u64 }
  record OutputChunk { bytes: bytes 1048576 runs: list 65536 OutputRun }
  record OutputGap { bytes: u64 }
  enum OutputPart { begin: OutputBegin, chunk: OutputChunk, gap: OutputGap, end: OutputEnd }
  record OutputRecord { at: u64 part: OutputPart }
  record OutputPage { process: OutputProcess records: list ROWS OutputRecord before: option Cursor after: Cursor }
  record OutputFrontier { attempt: u64 process: u32 length: u64 ended: bool }
  # Read: processes: ReadProcesses, output: ReadOutput
  # ReadValue: processes: ProcessPage, output: OutputPage
  # Task: output: option OutputFrontier = none
  ```

  `Cursor` is the wire's, as an activity read's. ROWS is the wire's
  ceiling on a page's rows, and a page's records are carried within its
  ceiling on a page's bytes as an activity page's rows are
  (`ActivityPage`), where the wire's largest value needs it. A time is
  wall nanoseconds, as every time the client is sent (`reads.md`, section
  1): the engine's translation turns the record's milliseconds into
  them. A chunk's bytes are carried as kept, never read as text.
- **The engine's cursor,** the family `jig-engine-cursor`
  (`../../../protocol/client/README.md`, section 4), gains two forms,
  appended to its `Cursor`:

  ```
  record ProcessesCursor { task: u64 attempt: u64 process: u32 }
  record OutputCursor { task: u64 attempt: u64 process: u32 at: u64 }
  # Cursor: processes: ProcessesCursor, output: OutputCursor
  ```

  `ProcessesCursor` goes on past that process; `OutputCursor`'s `at` is
  an offset in the task's output log.
- **The client's contract** (`jig_client_domain::contract`) names them
  as the wire does: `Read::Processes { task, after }` and `Read::Output
  { task, attempt, process, from }`, `OutputFrom` with `Start`, `End`,
  `After(Cursor)` and `Before(Cursor)`; `ReadValue::Processes` and
  `ReadValue::Output`, holding `ProcessPage` and `OutputPage`;
  `OutputProcess`, `OutputEnd`, `OutputEnding`, `OutputRecord`,
  `OutputPart`, `OutputBegin`, `OutputChunk`, `OutputRun`, `OutputPipe`
  and `OutputGap`; and `Task`'s `output`, an `OutputFrontier`. Its times
  are its wall times, its label its text.

## 7. Testing

Focused unless named fuzzy.

- **The engine,** in the core's world (`jig/tests/core`), through a
  party's reads and watches: the frontier moving with a begin, a chunk, a
  gap and an end, a copy leaving it, and the task's watch sent a document
  for each record written while no tree watch of its lineage is marked
  by one; the processes listed by attempt then process, paged; a page
  from `Start`, from `End`, and on from `after` and `before`, each
  record once in stream order; a page at a running process's end, empty
  until a later record, then holding it; an ended task's output read; a
  party without a role answered unknown; a cursor of another process
  answered malformed; and, after the turns stage, the processes listed
  `gone` and a page answered gone.
- **The wire's two ends:** the clients' component, in its world
  (`jig/tests/engine-clients`), translating both reads in and their
  pages and the task's frontier out, times in nanoseconds; the client's
  link translating each to the contract's values; the engine's cursor's
  two forms both ways; the client wire's world (`jig/tests/client-wire`)
  holding the records' layouts, and, fuzzy, drawing them with a task's
  other fields.
- **Following, end to end,** in the client protocol world
  (`jig/tests/client-protocol`), temper's `draft/hook-output.md`, 8,
  part 5: a watcher that opens mid-process, reads from the start and
  follows to the end; one that loses its link and goes on from its
  cursor; and one that reads a dropped output.

## 8. Open questions

- **The processes in the document:** were the engine to hold a live
  task's places in memory, loaded with its run proof, its document could
  list them as the draft has it, saving a client a read when a process
  begins. Default: a read, until a client shows that read costs.
- **A page from an offset:** a client that wants output from a given
  offset walks from the begin or the end; a seek would need the store's
  index of offsets (`../../../protocol/store/output.md`, 9).
- **An agent's read:** a tool reading a task's output for whoever
  repairs a held job (temper's `draft/hook-output.md`, section 9) would
  read these pages under a run's standing.
