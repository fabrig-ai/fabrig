# What a hook prints

Draft, 2026-12-04, from a session with the user on 2026-12-04. Today a hook's output is gone once the hook ends, but for a failure's last few kilobytes of stderr. The user asked to keep it "more or less in the same way we store transcripts", to "cover all hooks outputs", with a lifecycle like transcripts' ("we prune old transcripts, we should do the same"), to surface it in the web UI, and "eventually [...] some streaming output too [...] (e.g. when clicking on a hook task)". This draft keeps every hook's and tooling command's output in a log of its task, beside its turns, dropped with them, and lets a client follow that log while the hook runs, so that what is kept and what is watched live are one stream. Its reasons, and the paths it doesn't take, are in [hook-output.notes.md](hook-output.notes.md).

## 1. In one page

- **What it keeps** (section 3): the output of each process a job runs, the hooks `pre-merge`, `merge` and `close`, an offer's `finish`, and the project's `prepare` and `key` commands, stdout and stderr in the order the worker read them, with when each began and how it ended. Bounded per process: the head as it comes and the tail at the end, with what was dropped between said.
- **Where** (4.3): a third log per task, its **output log**, beside its history log and its turns log (jig's `protocol/store/logs.md`, 1): skein-kv's payload log, compressed, appended before the commit that records it, linked into each generation, dropped whole. Its records are jig's, registered and converted as read as a turns log's are.
- **How it gets there** (4.1 and 4.2): the worker reads both pipes as it does today, cuts what it reads into chunks about once a second, and sends each up the link before the job's answer, kept until the engine says it is kept, as a run's parts are (jig's `protocol/channel/records.md`, 5). The engine commits each chunk to the task's output log.
- **How long** (section 5): with the task's turns, `retention.turns_ms` after it ends (14 days), by the same stage and the same drop (jig's `protocol/store/retention.md`, 6.1).
- **Live is the same log** (section 6; the user, 2026-12-04: "One path"): a client reads a process's output a page at a time from a cursor, and while it runs, the task's document says its length has grown, and the client reads on from where it was. One opened late reads from the start; one that reconnects goes on from its cursor. Nothing is kept twice.
- **In the web UI** (6.3): a job's task page shows each attempt's processes and their output, following a running one.
- **Built in six parts** (section 8), from measuring what fabrig's hooks print to the task's page, each landing on its own.
- **Later** (section 9): the `deliver` and `finish` checks of an agent's run, which smith runs in the run, by smith's channel to the same log; and a tool for an agent to read a task's output.
- **What stays** (section 7): every hook's contract, its time, its exit and its retries; the failure detail, the hold's reason and the operator lines; what an agent is told by a check; the turns and the transcript.

## 2. Today

| What runs | Who runs it | What is kept of its output |
|---|---|---|
| `pre-merge`, `merge`, `close` hooks; `prepare` and `key` commands | the worker's job capability (`../domain/worker/jobs.md`, 1) | stdout: nothing. stderr: the last 64 KiB in the worker (`tooling_log_bytes`, `../protocol/tooling.md`, 6), cut to the hub's 4 KiB `detail_bytes` in a failed job's answer, which goes to an operator line on the worker and on the engine and, its last 128 bytes, to the retry notice and the hold (`../domain/worker/jobs.md`, 4). A job that passes keeps nothing. |
| an offer's `finish` hook, a job of kind 5 | the worker's job capability (`../domain/worker/jobs.md`, 1) | stdout and stderr together, a tail within the check's bound, in a refused answer; nothing on a pass |
| `deliver` and `finish` checks in an agent's run | smith, in the run (smith's `domain/run-delivery.md`, 1.1) | a failing check's output tail, `shell_tail` (smith's `protocol/limits.md`, 2.2), in the feedback the agent reads, so in its turn; nothing on a pass |
| an agent's shell commands | smith, in the run | their head and tail within `shell_head` and `shell_tail`, in the tool's result, so in the turn |
| the worker's git operations | the worker | bounded stderr, as a step's fault in a failure's detail |
| CI | the forge | the forge's logs, read through the forge (`read_ci`) |
| temper itself | the box | operator lines in the box's logs (`../protocol/setup/box-supervision.md`) |

- **So the hooks lose the most:** the output of every process a job runs, but a failure's last 4 KiB of stderr; and every pass. A `close` that runs the whole gate for half an hour leaves 128 bytes on its hold.
- **The rest is out of scope:** an agent's commands keep in its turns what the agent saw, which is what their reader needs; git's faults are the worker's, said where they fail; CI's logs are the forge's, and temper reads them there; operator lines are the box's.

## 3. A task's output

### 3.1 Processes and chunks

- **A process** is one command a job's attempt runs: the attempt's processes numbered from 1 in the order the worker spawns them. A merge job runs at most two (`pre-merge`, then `merge`, `../protocol/hooks.md`, 2.1); a prepare job, its command or, for each member whose merge conflicts, its `pre-merge` and `merge` (`../domain/landing-prepare.md`, 1.4); a close job, one.
- **Its label is the application's words:** a line of text naming what ran, as temper's failure lines name it today (`../domain/worker/jobs.md`, 4): ``hook `.temper/hooks/close` ``, ``hook `.temper/hooks/merge`, member 2``, ``command `prepare` ``. jig carries it and shows it, and never reads it.
- **Its output is one stream of chunks:** the bytes read from stdout and stderr since the last chunk, in the order the worker read them, each run of bytes marked with the pipe it came from. A chunk's offset is the bytes of the process's output before it, both pipes counted, so a process's output has one length and one cursor. Its bytes are kept as read: neither text nor checked, the client rendering them (6.3).
- **A process begins and ends:** its first record says its label and when it began; its last, how it ended (its exit code, or the signal, the deadline or the cancel that ended it, as the job's answer says), when, and its totals, read and dropped. A process with no last record ended with its worker: its attempt's answer says how (jig's `domain/hosts/hub.md`, 9).

### 3.2 Bounds

- **Per process, a head and a tail:** the worker sends what a process prints until `output.head_bytes`; past it, it keeps reading, holds the last `output.tail_bytes` and, as the process ends, sends a gap, the bytes it dropped, then that tail. So a process keeps at most head and tail, as smith keeps a command's output (smith's `protocol/limits.md`, 2.2), and a reader is told where the gap is and how large.
- **A chunk** is at most `output.chunk_bytes`, sent once that much is read or `output.flush_ms` after its first byte, whichever comes first, and at the process's end.
- **The worker never stops reading.** A hook is never slowed by its output's way up: past the link's room (4.2) the worker gathers what it reads into the next chunk, and past `output.room_bytes` unacknowledged, drops what follows until room is made, sending a gap in its place. A gap is a fact of the stream, shown where it falls.
- **These are limits of the deployment,** named and overridden as the others (jig's `protocol/limits.md`, 4). Their defaults are an open question (section 10).

## 4. From the worker to the store

### 4.1 On the worker

- **Both pipes are read as today** (`../protocol/tooling.md`, 2), and what is read goes three ways: to the chunks (3.1); to the stderr tail that a failure's detail takes, unchanged; and, for a check, to its tail, unchanged.
- **Every process of a job,** whatever its kind: the job capability gives each process its number and label as it spawns it, and its end as it is gone.

### 4.2 Up the link

- **A record of its own, as a run's part:** `output` up, `output kept` and `output busy` down, as `part`, `part kept` and `part busy` are (jig's `protocol/channel/records.md`, 5), naming the task, the attempt, the process and the chunk's offset. A worker sends a chunk at once, again after every hello, and after a backoff when the engine is busy, until it is kept.
- **Before the answer:** a job's chunks go up before its answer, so the answer's commit finds its output's last record committed before it, as a run's turns go before its answer (jig's `domain/hosts/hub.md`, 4). Where the answer is sent with chunks still in flight, the hub sends it after them.
- **A room of its own:** a job's unacknowledged chunks count against `output.room_bytes`, never against a run's turns (jig's `domain/hosts/hub.md`, 4) or its other facts.
- **Idempotent by offset:** the engine keeps a chunk at its process's committed length, says kept for one below it, writing nothing, and keeps nothing of an attempt that is not its task's current one. So a resend after a lost link or an engine's restart writes each byte once.
- **jig's change of rule:** a job then reports its output before its answer, where today it reports nothing (jig's `domain/hosts/hub.md`, 9; `protocol/channel/records.md`, 4). It still takes no message, makes no call and gives no live content.

### 4.3 The output log

- **One per task,** its number `2^63 + task`, beside the history log `2 × task` and the turns log `2 × task + 1` (jig's `protocol/store/logs.md`, 1), so task logs are bound to tasks below `2^62` (section 10). In the store's `logs/`, so in its generation, its rehearsal and its drops (skein's `data/kv.md`, 6.1 and 6.4).
- **A record per chunk,** appended in the commit that keeps it, framed and compressed by skein-kv (`Store::frame`). A process's begin and end are records too.
- **Its records are jig's value types,** registered and converted as read, as a turns log's are (jig's `protocol/store/transcripts.md`, 6), and never written again.
- **Places, as the turns log's:** a row per process, its first record's offset, its length and its end once it has one, so a read starts at a process and walks forwards, and the task's document lists its processes without reading the log.
- **Bounded by its task:** its processes' heads and tails. A deployment's store grows by what its jobs print, within those bounds, until retention drops it.

## 5. Lifecycle

- **With the turns:** the turns stage drops a task's output log in the decision that drops its turns, at `retention.turns_ms` after the task ends, deferred while live work names it (jig's `protocol/store/retention.md`, 2 and 6.1). A job is named while its result is unread, so its output goes 14 days after it ends, in practice.
- **And whole, where the task goes whole:** a deleted project's task, and a forgotten task's remains (jig's `protocol/store/logs.md`, 9).
- **A dropped output reads as gone:** its processes listed by the task's document while its record stays, their output unread, as a task whose turns were dropped shows its activity without them (jig's `protocol/store/retention.md`, 7).

## 6. Reading and following

### 6.1 Reads

- **A task's processes:** in its document, each attempt's processes with their labels, lengths, ends and gaps, from the places (4.3).
- **A process's output,** a page of its chunks from a cursor, forwards, within a page's bound, read from the store as a page of turns is (jig's `protocol/store/transcripts.md`, 3), with the access of a task's activity (jig's `client/domain/contract/reads.md`, 1). The page says the cursor it ends at, and whether the process has ended. From its end, backwards, for a long output's last page first.

### 6.2 Following

- **No stream of its own:** while a process runs, each chunk the engine keeps changes its length in the task's document, so a watcher of the task is sent the document as for any change (jig's `client/domain/contract/watches.md`, 1.2), and reads the chunks past its cursor. A slow client sees fewer deliveries and reads more each time, never a gap.
- **What a watcher sees is what is kept** (the user, 2026-12-04, choosing one path over a live stream beside a record kept at the end): about a second behind the process, each chunk once, from wherever it started reading. A run's text is the other way, never stored and marked provisional (jig's `domain/engine/views.md`, 6), because a turn is its record; a hook's output has none but itself.

### 6.3 In the web UI

- **A job's task page** gains its output: each attempt, its processes by label, how each ended and how long it took, and the output of the one shown, the latest by default, stderr marked apart, a gap shown where it fell. A running process's output follows its end until the reader scrolls up. Today such a page is its header and "Its tasks" (`../client/pages/task.md`, 3).
- **Reached where the hook matters:** a change's merge job and a goal's close job are among "Its tasks", and a held job's hold links its output.
- **Rendered as text:** its bytes as UTF-8, an invalid sequence replaced, control sequences other than newline and tab shown escaped. Colours are later.

## 7. What stays

- **Every hook's contract:** what it is given, its exit codes, its time and its retries (`../protocol/hooks.md`, 2.1 and 2.3; `../protocol/tooling.md`, 2).
- **Every failure's words:** the job's failure detail and the operator lines, from the stderr tail as today (`../domain/worker/jobs.md`, 4); the hold's reason.
- **What an agent is told:** a check's feedback and a command's result.
- **Turns and transcripts:** their logs, reads and retention; nothing of a task's output reaches an LLM's context.

## 8. Parts, and how to check each

Each part lands on its own, in this order, each later one built on those before it. While they are built, only the focused and fuzzy suites run (`AGENTS.md`, section 5).

1. **The bounds, measured** (3.2): what fabrig's `close`, `merge` and `pre-merge` print, stdout and stderr, in bytes and in bytes compressed, from a run of each on a goal's branch. It sets section 10's defaults, or asks the user where they would differ. Checked by the figures, written into the milestone's design.
2. **The worker's chunks** (3.1, 3.2 and 4.1), in temper's worker: each process's number, label, chunks, head, tail and gaps, and its end. Checked by the worker's step tests: stdout and stderr interleaved come out in the order read, each run marked with its pipe; output past the head keeps the tail and says the gap; a process killed at its time keeps what it printed up to its kill; a link that takes nothing for a while never stops the process reading, and says what it dropped; a failure's detail is the same bytes as before.
3. **The link's records** (4.2), in jig: `output`, `output kept` and `output busy`, the hub's room and its resends, and a job's answer after its chunks. Checked by the hub's step tests and the channel's: a chunk sent again after a redial and kept once; a chunk below the committed length acknowledged and not written; a chunk of an attempt not the task's current one kept nowhere; the answer never ahead of its chunks; the records' layouts held by the channel's layout check (jig's `protocol/channel/layouts.md`).
4. **The output log** (4.3 and section 5), in jig's store: its number, its records' value types, its places, its commit, its drop with the turns. Checked by the store's step tests, with golden bytes for the records as for a history record (jig's `protocol/store/logs.md`, 10); by the store's world, crashed at every file operation, finding each process's output as the acknowledged commits left it; by a generation's link and a rehearsal's copy; and by the turns stage dropping it, a read after the drop answering it gone.
5. **Reads and following** (6.1 and 6.2), in jig's engine and client contract: the processes in a task's document, a process's output read a page at a time, and the document's change as a chunk commits. Checked by the contract's tests and a world in which a watcher opens mid-process, reads from the start and follows to the end; one that loses its link and goes on from its cursor; and one that reads a dropped output.
6. **The task's page** (6.3), in temper's web client. Checked by the client's view tests, and by a browser story of a job's page following its hook to its end, written and compiled, and run after landing (`AGENTS.md`, section 5).

## 9. Later

- **A run's checks:** smith runs `deliver` and `finish` in the run (smith's `domain/run-delivery.md`, 1.1), so their output is smith's to send: a record of smith's channel up from the run (smith's `protocol/channel.md`, 4), which jig's hub takes as a job's chunk, of the run's task and attempt, to the same log. What the agent is told stays the tail it is told today. Its own milestone, since it changes smith's channel.
- **An agent reads a task's output:** a tool, as `read_ci` reads the forge's logs, so that whoever repairs a held merge or close reads why it failed past the 128 bytes of its hold.
- **Colours,** where a hook prints them with no terminal.

## 10. Open questions

- **The output log's number:** `2^63 + task`, task logs then bound below `2^62`, where every deployment's tasks are (4.3). The other ways: a file per task beside the store, as transcripts were before task logs (jig's `protocol/store/transcripts.md`, 1), a second format to keep; or a job's unused turns log, which a run's checks (section 9) could not share. Recommended: `2^63 + task`.
- **The bounds' defaults:** recommended `output.head_bytes` 8 MiB and `output.tail_bytes` 1 MiB per process, `output.chunk_bytes` 64 KiB, `output.flush_ms` 1,000 and `output.room_bytes` 1 MiB, after measuring what fabrig's `close` prints, which runs the whole gate: the first milestone measures it and sets them.
- **Its own horizon:** output could go before the turns, where it outweighs them. Recommended: with the turns, one stage and one limit, until the census of the logs' bytes (skein's `data/kv.md`, 12) shows it heavy.
- **A pass's output:** kept as a failure's, bounded the same. Keeping only failures would save the store but lose a slow pass's timings. Recommended: keep both.
