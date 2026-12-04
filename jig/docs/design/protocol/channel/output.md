# A job's output up the channel

Provisional, 2026-12-04. How the output of the processes a job runs goes
from the worker's job capability, through its hub and the channel, to
the engine, which keeps each record of it once in its task's output log
(`../store/output.md`). It carries temper's `draft/hook-output.md`, 4.2,
for jig. What a process's output is, and how a worker reads and bounds
it, are that draft's sections 3 and 4.1, the application's; how a client
reads it is its section 6. The records cross as a run's parts do
(`records.md`, 5), and the hub keeps them as it keeps a run's turns
(`../../domain/hosts/hub.md`, 4), in a room of their own.

## 1. In one page

- **Three records** (2): `output` up, one record of a process's output,
  numbered within its attempt; `output kept` and `output busy` down, by
  that number, as `part`, `part kept` and `part busy` are.
- **A job tells its output one record at a time** (3): the job
  capability tells the hub each record of its processes, one process
  after another, and tells the next once the hub has taken the last.
- **The hub keeps each until the engine keeps it** (4): sent at once,
  again after every hello and after a backoff when the engine is busy,
  within `output.room_bytes` a job. A job's answer goes once all its
  output is kept.
- **The engine keeps each once** (5): a record of its task's live
  attempt that follows the last it kept, written with the attempt's run
  proof in one commit and acknowledged once durable; a copy acknowledged
  again and written nowhere; a record of any other attempt kept nowhere.
- **Only where the other side has them** (6): a worker whose engine
  takes no `output` settles each record at once and keeps nothing.

## 2. The records

```
# A record of a process's output, told by a job (protocol/channel/output.md, 2).
record Output { task: u64 attempt: u64 number: u32 process: u32 at: u64 part: OutputPart }
enum OutputPart { begin: OutputBegin, chunk: OutputChunk, gap: OutputGap, end: OutputEnd }
record OutputBegin { label: text 256 started: u64 }
record OutputChunk { bytes: bytes 1048576 runs: list 65536 OutputRun }
record OutputRun { pipe: OutputPipe length: u32 }
enum OutputPipe { stdout, stderr }
record OutputGap { bytes: u64 }
record OutputEnd { ending: OutputEnding ended: u64 read: u64 dropped: u64 }
enum OutputEnding { exited: OutputExited, signalled: OutputSignalled, deadline, cancelled }
record OutputExited { code: u8 }
record OutputSignalled { signal: u8 }
record OutputKept { task: u64 attempt: u64 number: u32 }
record OutputBusy { task: u64 attempt: u64 number: u32 }
```

- **`FromWorker` gains `output: Output`; `FromEngine` gains
  `output_kept: OutputKept` and `output_busy: OutputBusy`,** each
  appended, a kind numbered by its place (`wires.md`, 4): `0x0114` up,
  `0x0195` and `0x0196` down. `jig-worker-wire` keeps its version: an
  added variant and added declarations, a layout a plan derives both
  ways (`layouts.md`, 2.2).
- **Its part is the output log's record's:** a begin, a chunk, a gap or
  an end, with the meanings, the order and the bounds of
  `../store/output.md`, 2, its declarations copied into the wire's
  schema since each family holds its own. `at` is the record's offset in
  its process's output, `process` its number within the attempt, from
  one.
- **Numbered within its attempt,** from one, in the order the hub sends
  them, apart from the attempt's turns and parts. `output kept` says the
  engine has kept that record and every earlier one of the attempt, so
  the worker may forget them; `output busy` says to send that record
  again after a backoff.
- **The domain's values** are `jig-domain-link`'s, the vocabulary the
  hub and the engine both name. The output log's part types are
  declared there and named by the core's vocabulary, one type each for
  the link, the hub, the engine and the store:

  ```rust
  // jig-domain-link
  pub struct Output { pub number: u32, pub process: u32, pub at: u64, pub part: OutputPart }
  pub enum OutputPart { Begin(OutputBegin), Chunk(OutputChunk), Gap(OutputGap), End(OutputEnd) }
  // OutputBegin, OutputChunk, OutputRun, OutputPipe, OutputGap, OutputEnd, OutputEnding:
  // the fields `../store/output.md`, 2 names, moved here from jig-domain-core-vocabulary.
  pub enum LinkUp { /* as before */ Output { run: Token, attempt: Token, output: Output } }
  pub enum LinkDown { /* as before */ OutputKept { run: Token, attempt: Token, output: u32 } }
  ```

  `output busy` reaches no domain, as `part busy` doesn't: the worker's
  link times its backoff and asks its root to send the record again (4).
- **Their rows** are `records.md`, sections 1 and 2.
- **A chunk on the link is the deployment's:** at most
  `output.chunk_bytes` bytes, in at most as many runs, never past the
  ceilings above. The link's bounds take it as they take a turn's from
  `hub.turn_bytes` (`README.md`, section 10), so the largest `output`
  frame, its runs costing bytes of their own, lies within the stream's
  room, `io.output`, checked at start as every kind's is
  (`liveness.md`, 1). At the ceilings, 1,048,576 bytes in 65,536 runs, a
  frame would pass 1,376,000 bytes, beyond the stock's and small's room
  of 1,048,576, which stays as it is: a room both ends must declare
  alike (`README.md`, 4.1) isn't raised for a bound no worker reaches.
- **`output.chunk_bytes`** is a limit of the deployment's, jig's,
  overridden by its name and read at start (`NextStart`): the most a
  job's capability puts in one chunk (temper's `draft/hook-output.md`,
  3.2) and the most the link carries, one figure for both. The stock's
  and small's are 65,536 bytes, that draft's section 10 recommendation,
  which the figures of fabrig's hooks bear out (temper's
  `domain/worker/output.md`, 7). The store keeps the ceilings
  (`../store/output.md`, 2).

## 3. What a job tells

```rust
// jig-domain-host
pub enum FromJob { /* as before */ Output { owner: Token, process: u32, at: u64, part: OutputPart } }
pub enum ToJob { /* as before */ OutputTaken { owner: Token } }
```

- **A record for each begin, chunk, gap and end** of each process the
  job runs, as the application makes them (temper's
  `draft/hook-output.md`, 3.1): its process numbered from one in the
  attempt in the order spawned, `at` its offset in that process's
  output. The hub carries a label, a chunk's bytes and an end, and never
  reads them.
- **One process after another:** a process's begin first, at 0; then
  its chunks and gaps, each at the offset the one before it left; then
  its end; and the next process's begin only after that end. This is
  the order the engine keeps (5), and a record out of it is kept
  nowhere. Every job temper runs, runs its processes one after another
  (temper's `draft/hook-output.md`, 3.1), and an order of one process at
  a time lets the engine judge each record against one fixed record of
  its attempt (5).
- **One record at a time:** the capability tells a record, and tells
  the next once the hub answers `OutputTaken` for it: at once while the
  job's room holds it, later when room is made (4). Meanwhile the
  capability goes on reading its processes, gathering what they print
  into its next record and, past its own bounds, leaving it out as a gap
  (temper's `draft/hook-output.md`, 3.2): a process never waits on its
  output's way up.
- **From its preparation until it is gone:** the hub takes a job's
  records from the start of its workspace's preparation, cancelled or
  not, until the capability says `Gone`, and drops any other, answering
  none: an application's preparation may run the job's first processes
  (temper's merge job runs its `pre-merge` hook there, temper's
  `domain/worker/output.md`, 2), and they are the job's as much as
  those it runs after `ToJob::Run`. A preparation that settles, prepared
  or not, settles once its records are told, so a preparation that
  fails or is cancelled loses none of them as the job concludes
  (temper's `domain/worker/output.md`, 5). A root with no job capability
  tells none, and is told `OutputTaken` never.
- **Within the wire's bounds:** a chunk of at most 1,048,576 bytes in at
  most 65,536 runs, a label of at most 256 bytes. The hub drops a record
  past them, since no link carries it, and answers it taken. A record
  within them but past the deployment's, a chunk over
  `output.chunk_bytes` (2), the worker's link settles at once with
  `LinkDown::OutputKept`, as it settles a record its engine doesn't take
  (6), and sends nothing: kept nowhere either way.

## 4. The hub

- **Numbered and sent at once:** the hub numbers each record it takes
  within the job's attempt, from one, in the order told, and sends it up
  as `LinkUp::Output`.
- **A room of its own:** a job's records not yet kept count against
  `output.room_bytes`, each its label's or chunk's bytes, 8 for each of
  its runs and 67 more, at least its frame, never against a run's turns
  (`../../domain/hosts/hub.md`, 4) or its other facts. A record that
  would pass the room waits, unnumbered and unsent, until `output kept`
  frees enough or the job holds no other, so one record past the room
  alone still goes, and a job holds at most its room and one record more,
  gone or not.
- **Kept until the engine keeps it:** `output kept` frees its record and
  every earlier one of the attempt, then takes the waiting record if it
  now fits. Each record not kept is sent again after every hello, in
  order, after the run's turns and parts and before the answers the hub
  keeps (`records.md`, 3), and after a backoff when the engine answers
  `output busy`: the worker's link times it, `link.busy_ms`, as for a
  part, and asks its root to send that record again, which the hub
  gives by its number.
- **`output.room_bytes`** is a limit of the deployment's, jig's,
  overridden by its name as every limit is (`../limits.md`, 2 and 4),
  read by the hub at its start (`NextStart`). The stock's is 1,048,576
  bytes and small's 65,536: temper's `draft/hook-output.md`, section 10's
  recommendation, kept by the figures of what fabrig's hooks print, with
  its one cost (temper's `domain/worker/output.md`, 7). The other
  `output.` names are the application's
  worker's bounds (that draft's 3.2), each read by its owner, but
  `output.chunk_bytes`, jig's too since the link carries it (2).
- **Within the channel's caps:** a record the hub sends is never refused
  at the channel's entrance (`liveness.md`, 1). The worker's output cap
  counts, for each job it may host, its room and one largest `output`
  frame more, in bytes, and a frame for each 64 bytes of the room and
  one more; the engine's counts an `output kept` or `output busy` for
  each record that room may hold. So the room counts each record at
  least its frame: its runs at 8 bytes each, and 67 more past its
  frame's header and fields.
- **The answer after its output is kept:** a job's answer is built when
  its capability says it is gone (`../../domain/hosts/hub.md`, 9). A
  record still waiting when the job goes is taken as any other, once
  room is made. The hub sends the answer once `output kept` has come for
  the job's last record, with none waiting. So the answer's commit finds
  every record of the job's output committed before it, as
  a run's answer goes after its turns (`../../domain/hosts/hub.md`, 4),
  whatever the engine answered busy; and a record sent after its
  attempt's answer would find the attempt answered and be kept nowhere
  (5). Until then the job is hosted, ending, and every hello lists it so.
- **Lost with the worker:** records not kept when a worker dies are lost
  with it, as its turns are. The store keeps what was kept, and a
  process with no end ended with its worker, or in a way the application
  could not see: its attempt's end says how (temper's
  `draft/hook-output.md`, 3.1; `domain/worker/output.md`, 5). A worker past its stop bound
  exits whatever it holds (`../../domain/hosts/hub.md`, 7).

## 5. The engine

- **Admitted as a part is** (`records.md`, 5): the fleet takes a record
  of its task's live attempt, a job's or a run's, from the channel of
  the worker hosting it, within `fleet.turns` with the turns and parts
  it waits on, and answers `output busy` past it. A record of an
  attempt that is not its task's live one, unknown, fenced or answered,
  is acknowledged with `output kept` and kept nowhere.
- **The run proof keeps the last record kept** of its attempt: its
  number, its process, that process's committed length, the offset past
  its last chunk or gap, and whether it ended. It is the core family's,
  an added field whose default is none (`../store/layouts.md`, 1):

  ```
  record OutputProof { number: u32 process: u32 length: u64 ended: bool }
  # RunProof's field: output: option OutputProof = none
  ```

- **Judged by its number, then by where it lies:**
  - **At or below the proof's number,** a copy, sent again after a lost
    link or the engine's restart: acknowledged again once the commits
    queued before it are durable, nothing written. So a record below its
    process's committed length is acknowledged and not written.
  - **Past the one after it:** one before it is missing, answered busy
    or still on its way. Answered `output busy`.
  - **The one after it,** kept where it follows the proof: a begin at 0
    of the process after the proof's, once the proof's has ended, or of
    process 1 where the proof is none; or a chunk, a gap or an end of the
    proof's process at its committed length while it runs, a chunk's
    runs adding up to its bytes, none of length 0, and a gap of more
    than 0. Kept, it goes as `Write::Output` with the run proof moved to
    it, in one commit (`../store/output.md`, 3), and is acknowledged
    once that commit is durable. One that doesn't follow is acknowledged
    with only the proof's number moved, written nowhere: no worker's
    record fails a commit, which would stop the engine
    (`../store/output.md`, 3, `Check(Output)`).
- **Across the engine's restart:** the run proof is loaded with its
  claim (`../../domain/engine/restart.md`, 3), so the fleet's adoption
  knows the last record kept, as it knows the last part; the worker
  sends again everything not acknowledged, and each record is kept once.
- **Why the run proof as well as the place:** the store's place holds
  each process's length for a reader (`../store/output.md`, 1); the
  proof holds the one record the core judges against, loaded with the
  attempt and moved in the same commit as the place, so the core judges
  without reading the store.
- **The core's write** is `Write::Output { task, record }`, its record
  the stored `OutputRecord` of `../store/output.md`, 2, the attempt and
  the told record's process, offset and part; the application's root
  routes it to the store as it routes every write.

## 6. Layouts

- **Only where the other side has them,** as parts (`records.md`, 5):
  a worker sends `output` only where the engine's terms list it. After
  a hello whose terms lack it, the worker's link answers each record
  the hub sends with `LinkDown::OutputKept` at once, so the hub frees it
  and an answer never waits on an engine that keeps no output. The
  engine sends `output kept` and `output busy` only to a worker that
  sent the record they answer, so only where the worker's layout has
  them; both are among the kinds sent to a running attempt
  (`layouts.md`, 5.2).
- **A worker without `output`** sends none, and its jobs' output is not
  kept: its hub is a build before this one.

## 7. Testing

Focused unless named fuzzy.

- **The channel's layout check** (`layouts.md`, 8): the three kinds
  against the schema; each record both ways at both worker layouts, the
  older without them; `output` to an engine's layout without it, and
  `output kept` and `output busy` to a worker's layout without them,
  refused per value; the fuzzy layouts sweep drawing them with every
  kind. The wire's sizes: a chunk's bounds from `output.chunk_bytes`,
  its largest frame within the room at the stock's and small's figures
  and refused at start past it; the caps counting each job's output
  room (4).
- **The worker's link,** in its world (`jig/tests/worker-link`):
  `output` sent where the engine's terms list it and settled at once
  where they don't, or where its chunk passes `output.chunk_bytes`; `output kept` handed up; `output busy` timed and the
  record asked for again, its timer cleared by its `output kept`.
- **The engine's component,** in its world (`jig/tests/engine-workers`):
  `output` read up as `LinkUp::Output`; `output kept` and `output busy`
  sent to a worker whose layout has them.
- **The hub,** its step tests and its world (`jig/tests/host`): records
  numbered in the order told; the room, a waiting record and its
  `OutputTaken` once room is made, one record past the room alone;
  a record waiting when its job goes, taken only once room is made;
  records sent again after a hello, in order, before the answers, and
  after busy; an answer held until its last record is kept, across a
  redial too; records outside a job's life dropped; a link whose engine
  takes no `output`.
- **The engine,** the core's step tests and its world (`jig/tests/core`):
  a record sent again after a redial and after the engine's restart,
  kept once; a copy acknowledged and not written; one past the next
  answered busy; one that doesn't follow acknowledged and not written;
  a record of an attempt not its task's live one kept nowhere; and a job
  ended past the turns horizon losing its output, its processes still
  listed (`../store/output.md`, 8).
- **End to end,** in the channel's world (`jig/tests/channel`): a job's
  output through the hub, the link and the engine into its output log,
  the link lost and the engine restarted midway, each record kept once
  and the answer committed after the last.

## 8. Open questions

- **A run's checks:** smith's `deliver` and `finish` checks (temper's
  `draft/hook-output.md`, section 9) would send their output as records
  of the run's attempt, which the engine already keeps for any live
  attempt; the hub would take them from smith's channel.
- **Processes side by side:** a job whose processes ran at once would
  need the run proof to hold each running process, and a page of the
  output log would pass over more records (`../store/output.md`, 9).
