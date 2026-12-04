# A job's output on the worker

Provisional, 2026-12-04. How the worker reads, cuts and bounds what each
process of a job prints, and tells it to jig's hub, which carries it to
the task's output log (jig's `protocol/channel/output.md`; jig's
`protocol/store/output.md`). It carries `../../draft/hook-output.md`,
3 and 4.1, for the worker: the records, their order and their wire are
jig's; which processes, their labels, their bounds and how the worker
holds them while the link is slow are temper's, and this document's.

## 1. In one page

- **Every process a job runs** (2): numbered from one in its attempt in
  the order spawned, labelled in the words of temper's failure lines.
- **One stream per process** (3): stdout and stderr in the order read,
  each run of bytes marked with its pipe, cut into chunks of at most
  `output.chunk_bytes`, each told once full or `output.flush_ms` after
  its first byte. The first `output.head_bytes` go as they come; past
  them the worker keeps reading and holds the last `output.tail_bytes`,
  told at the end after a gap saying what it left out.
- **Never held up** (4): one record is told at a time, and while the hub
  has no room the worker gathers one chunk and leaves out what follows
  as a gap. Nothing a process prints waits on its way up.
- **An end, then the job** (5): how the process ended, when, and its
  totals; the job is gone only once its last process's end is told.
- **Beside the failure's detail** (6): the stderr tail a failure's
  detail takes, and a check's tail, are kept as before, from the same
  reads.
- **Its bounds, from what fabrig's hooks print** (7).

## 2. Processes

- **Which:** each process a job's attempt spawns for a hook or a
  project command: a merge job's `pre-merge`, then its `merge`
  (`../../protocol/hooks.md`, 2.1); a prepare job's command, or, for each
  member whose merge conflicts, that member's `pre-merge` and `merge`
  (`../landing-prepare.md`, 1.4); a key job's command; a close job's
  `close`; a finish job's `finish` (`jobs.md`, 1). The worker's own git
  operations are none of them. A hook found absent, or refused before it
  spawns, has no process: its failure says why, as it does today
  (`jobs.md`, 4).
- **Numbered** from one within the attempt, in the order spawned,
  whatever path spawns it: the job capability's command or check, the
  merge job's preparation running `pre-merge`, or a prepare's members'
  hooks. One count per attempt, so a merge job's `pre-merge` is 1 and
  its `merge` 2. A process begins when its spawn succeeds; its begin
  record's `started` is the wall clock then.
- **Labelled in temper's words,** as its failure lines name it
  (`jobs.md`, 4): a hook as ``hook `P` ``, P its path in its repository
  as `hook_failure` writes it (`temper-protocol-hooks`); a prepare
  member's hook with `, member N` after it, N the member's place from one
  in the landing's order; a project command as ``command `V` ``, V its
  verb, `prepare` or `key`. So ``hook `.temper/hooks/close` `` and
  ``hook `.temper/hooks/merge`, member 2``. A label past the wire's 256
  bytes (jig's `protocol/channel/output.md`, 2) is cut there, at a
  character's boundary. jig carries a label and never reads it.

## 3. The stream

- **One stream per process:** every byte read from its stdout and its
  stderr, in the order the worker read them, each run of consecutive
  bytes from one pipe marked with that pipe. Its length counts every byte
  read, kept or left out, and each record stands at an offset in it: a
  begin at 0, a chunk or a gap at its first byte's, an end at the
  stream's length (jig's `protocol/store/output.md`, 2).
- **Its head** is its first `output.head_bytes` bytes, told in chunks as
  they are read.
- **A chunk** gathers head bytes in the order read, a run per change of
  pipe: at most `output.chunk_bytes` bytes, and at most 65,536 runs, the
  wire's ceiling (jig's `protocol/channel/output.md`, 2). It is due once
  full, once `output.flush_ms` has passed since its first byte, or once
  nothing more can join it, at the head's end or the process's. A read
  that crosses a chunk's bound or the head's end is split there.
- **Its tail:** past the head the worker keeps reading every byte, and
  holds the stream's last `output.tail_bytes` with their pipes. At the
  process's end it tells a gap for what lies between what it told and
  the tail, then the tail in chunks, each within the same bounds.
- **A gap** stands for consecutive bytes left out, at the offset of the
  first: between the head and the tail, or while the hub has no room
  (4). Bytes left out next to each other make one gap, and a gap is
  never empty.
- **So a process keeps at most its head and its tail,** every byte
  between is in a gap, and a reader finds each byte once and each gap
  where it fell.

## 4. Never held up

- **One record at a time:** the worker tells the hub a record, and the
  next once the hub has taken it (`OutputTaken`; jig's
  `protocol/channel/output.md`, 3), in stream order, a job's processes
  one after another: a process's begin only once the one before it has
  told its end.
- **The process is never waited on:** the worker reads each pipe as fast
  as it gives bytes, whatever the hub has taken. While a record waits to
  be taken, the head's bytes gather into the next chunk; once that chunk
  is full, the bytes after it are left out and counted. When that chunk
  is told, the bytes left out close into a gap, told next, and the
  bytes after them gather afresh.
- **A later process the same way:** one that begins while an earlier
  one's records still wait gathers and leaves out as above, its begin
  waiting its turn. Each process whose records wait keeps its own:
  its begin, one chunk gathered, a gap, its tail and its end, none
  folded into another's; so a job holds a record told and, for each
  such process, at most a chunk and a tail. A job's processes are few,
  two for a merge and two for each conflicting member of a prepare
  (2), so the hold stays bounded without a rule across processes: the
  hub's room (`output.room_bytes`, jig's `protocol/channel/output.md`, 4)
  bounds what waits up the link, and these bounds the rest (2026-12-04,
  on the chunking change's question: a bound of two tails a job would
  fold a third process's tail into a gap, a rule of its own for a stall
  rare enough not to need it).

## 5. The end

- **How it ended,** as the job's answer says: exited, with its code;
  signalled, by a signal the worker didn't send, with its number;
  deadline, killed by the worker at the job's deadline or at the hook's
  own time (`../../protocol/hooks.md`, 2.3); cancelled, killed at the
  job's cancel. `ended` is the wall clock when the worker saw it end,
  `read` the stream's length and `dropped` the bytes in its gaps.
- **Told at the end, in order:** the chunk gathering, the gap before the
  tail and the tail, then the end record. A process killed keeps what it
  printed up to its kill, since its pipes are read to their end after
  it, as they are today.
- **The job goes after its output:** the worker says a job is gone (jig's
  `domain/hosts/hub.md`, 9) only once its last process's end is told; a
  record told and not yet taken then is the hub's to keep (jig's
  `protocol/channel/output.md`, 4). A process cut off as its worker
  aborts has no end: its attempt's answer says how it ended
  (`../../draft/hook-output.md`, 3.1). Nor has one whose exit the
  worker could not see, its wait failing after the spawn: what it
  printed is told to its pipes' end, then no end record, since no
  ending would be true, and the job's failure says why as it does
  today (`jobs.md`, 4); the job tells no later process's records, as
  none may follow a process without its end (jig's
  `protocol/channel/output.md`, 3). A kernel's failure rare enough to
  need no ending of its own on the wire or in the store (2026-12-04, on
  the sending change's question).
- **The preparation settles after its output too:** the processes a
  job's workspace preparation runs (a merge job's `pre-merge`, a
  prepare's members' hooks, 2) are told while it prepares, the hub
  taking them then (jig's `protocol/channel/output.md`, 3), and the
  worker says the workspace prepared, or that it would not prepare,
  only once their last end is told. A preparation that fails, or is
  cancelled, goes straight to the job's answer, and its records go up
  before it; one that prepares lets the job run after them, in order
  (2026-12-04, on the sending change's question: buffering them until
  `ToJob::Run` would lose every one of a failed preparation's records,
  the ones most wanted).

## 6. Beside the failure's detail

- **Each read goes three ways** (`../../draft/hook-output.md`, 4.1): to
  the job's output; to the stderr tail a failure's detail takes,
  `tooling_log_bytes` (`../../protocol/tooling.md`, 6; `jobs.md`, 4); and,
  for a finish check, to its combined tail (`jobs.md`, 1). The last two
  are kept as before, and give the same bytes: the output's tail is a
  hold of its own.
- **stdout,** read and dropped before, goes to the output alone.
- **The output reaches no answer, no line and no agent:** a failure's
  detail, the hold's reason and the operator lines stay as they are
  (`../../draft/hook-output.md`, 7).

## 7. The bounds

| Name | Owner | Stock | Small | Range | Applies |
|---|---|---|---|---|---|
| `output.head_bytes` | the job capability | 8,388,608 | 16,384 | 0 to 1,073,741,824 | next start |
| `output.tail_bytes` | the job capability | 1,048,576 | 4,096 | 0 to 67,108,864 | next start |
| `output.flush_ms` | the job capability | 1,000 | 1,000 | 100 to 60,000 | next start |
| `output.chunk_bytes` | jig's link, read by the job capability too | 65,536 | 65,536 | jig's | next start |
| `output.room_bytes` | jig's hub | 1,048,576 | 65,536 | jig's | next start |

- **Limits of the deployment,** named and overridden as the others
  (`../../protocol/configuration/limits.md`, 3): the first three are
  temper's, shared by the engine and the worker
  (`../../protocol/services.md`, 3); the last two jig's (jig's
  `protocol/channel/output.md`, 2 and 4). A head or a tail of 0 keeps
  none.
- **What fabrig's hooks print,** modelled on 2026-12-04 from the hooks'
  code (fabrig's `.temper/hooks/close`, `tools/pre-pr/pre_pr.py`,
  `tools/tiers/one_process.py`, `tools/tiers/cpu.py`,
  `tools/merge/merge.py` and `tools/citations/replay.py`) and fabrig's
  test names, since none of the goal's agents runs a hook; deflated as
  the output log keeps a record, per 64 KiB chunk:

  | Hook | stdout | stderr |
  |---|---|---|
  | `close`, a goal of one worker crate, about 2,000 tests | about 0.55 MB of test lines, 0.1 MB deflated, and each profile's test listing, about 0.25 MB | none; 128 bytes on a refusal, 152 on a break |
  | `close`, all of temper's 19,269 tests | 5.2 MB of test lines, 1.0 MB deflated, and listings of about 2.3 MB | as above |
  | `close`, the five trees' 43,923 tests | 11.7 MB of test lines, 2.3 MB deflated, and listings of about 5 MB | as above |
  | `merge` | none | up to 200 bytes; tens of KB of cargo's lines where it regenerates |
  | `pre-merge` | none | none; one line on an error |

- **close prints almost all of it on stdout:** fabrig's check joins each
  step's stderr into its stdout, and prints a line per test as it ends
  (about 101 bytes), each profile's test listing as one line, a line of
  timings per test at each profile's end (about 171 bytes), and its
  summary last, within 8 KiB. A failing test adds its whole captured
  output, twice where it runs again alone.
- **So the recommended bounds hold** (`../../draft/hook-output.md`, 10):
  a head of 8 MiB keeps every merge and a narrow goal's close whole, and
  a wide one's first 8 MiB; a tail of 1 MiB keeps the summary and the
  last few thousand timings; 64 KiB chunks and a second's flush carry a
  close's steady test lines about once a second and its bursts in
  pieces. A close keeps at most 9 MiB, about 1.8 MiB in the store.
- **The room's one cost:** a wide close prints its listing and its
  timings, a few MB each, at once. A narrow close's fit the hub's 1 MiB;
  a wide one's pass it wherever the link is slower than the burst, and
  what it hasn't taken is left out as a gap (4). The room stays 1 MiB:
  those bursts are a close's least read lines, and a larger room grows
  every hosted job's hold and the channel's caps (jig's
  `protocol/channel/output.md`, 4).

## 8. Testing

Focused unless named fuzzy; what jig's records do on the link and in
the store is jig's (jig's `protocol/channel/output.md`, 7).

- **The chunking's step tests:** stdout and stderr interleaved come out
  in the order read, each run marked with its pipe; output past the head
  keeps the tail and says the gap; a chunk due at its bound, at its
  flush and at the end, and split at the runs' ceiling; a hub that takes
  nothing for a while leaves out what passes the gathering chunk, as one
  gap after it; a job's second process begun only after the first's
  end; a label cut at its bound.
- **Fuzzy:** reads drawn of either pipe and any length, takings and
  times drawn, against a copy of the stream: every byte told once at its
  offset or counted in a gap, chunks and runs within their bounds, at
  most one record waiting, the head whole and the tail whole wherever
  the hub kept up, and each end's totals.
- **The worker's, in its domain world** (`temper/tests/worker/domain`)
  and its step tests: each process of a merge, close and finish job told
  with its number and label; stdout and stderr interleaved as read; a
  process killed at its hook's time keeps what it printed up to its kill
  and ends at its deadline; a cancel ends it cancelled; a hub that takes
  nothing for a while never stops the process being read, the gap told
  once it takes again and the job gone only after its last end; a
  failure's detail and a check's tail the same bytes as before.

## 9. Open questions

- **Measured figures:** the figures of 7 are modelled from the hooks'
  code, not taken from a run. The first closes the worker keeps give
  each process's `read` and `dropped`, and the output log its bytes, to
  check them against; where a close's bursts leave gaps a reader needs,
  `output.room_bytes` is raised.
- **Processes side by side:** a job whose processes ran at once would
  need its own order (jig's `protocol/channel/output.md`, 8).
