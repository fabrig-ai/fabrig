Contract: how a party's client lists the processes a task's jobs ran, reads a process's output a page at a time, and follows a running one; applications' clients that show a job's output depend on it.

# A task's output

The output is kept in the task's output log as the engine keeps each record a worker sends; what a client shows of it is the application's. What a client follows live is what is kept: the output has no stream of its own. The records are the client wire's `OutputFrontier`, `ReadProcesses`, `ProcessPage`, `ReadOutput`, `OutputFrom`, `OutputPage` and the `Output*` records they hold, in [`client-v45.schema`](../../../../../crates/jig-client-protocol-wire/schema/client-v45.schema). The area's map is [`README.md`](README.md).

## Where its output has reached

- **`output`, a field of the task's document:** its run's output frontier: the attempt of the task's run, the process the engine last kept a record of, that process's committed length, and whether its end is kept. None where the task holds no run, or its run has kept no process: a task never claimed, an ended task, and every retained document.
- **It moves with each record kept:** a begin moves the process and sets its length to 0; a chunk or a gap moves the length; an end sets it ended. A record that does not follow moves nothing the frontier shows, so the document stays equal and is not sent.
- **It marks its task's watches alone,** never a tree, chips, a task query, an inbox or a summary. A job printing steadily marks its task about once per flush of its output.
- **A frontier, not the list:** a job's processes across its retries can outgrow a document's bounds, so the list is a read of its own.

## Its processes

- **`processes{n, after}`:** the task's processes, by attempt then process, a page at a time, each with its label, start, committed length, gaps and, once kept, its end (an exit code, a signal, a deadline or a cancellation, with the bytes read and dropped).
- **Its page** goes on past the last given, none past the task's last process, and says `gone` where the task's output log was dropped. A task with no output answers an empty page.

## A page of a process's output

- **`output{n, attempt, process, from}`:** a page of one process's records: forwards from its begin (`start`), backwards from its last committed record (`end`), or on from a page's `after` or `before` cursor.
- **Its records** are the log's: a begin, chunks (bytes as kept, never read as text, with their pipe runs) and gaps, each at its offset, and an end. A page gives them in stream order whichever way it was read, within the page's rows and bytes.
- **Its page** holds the process as the read found it, so its length and end say what lay past the page; `before`, none at the begin; and `after`, always given. At a running process's committed end, `after` is where a follower reads on, and a read from it before anything follows answers an empty page with the same `after`.
- **A cursor** is the engine's, opaque, good in either direction across restarts and links while the log is kept. One naming another task, attempt or process, or given by another read, is answered malformed.
- **Its refusals:** unknown, where the task is not there, the party may not see it, or it has no such process; gone, where the task has no output log; malformed, for a cursor not this process's, a record that cannot be read whole, or an answer past the wire's bounds; busy, as any read.
- **Access** for both reads is a task's activity's: a party with a role in the task's project reads a live task's output and an ended one's alike.
- **Times** are wall nanoseconds, as every time the client is sent.

## Following

- **A client follows a running process by watching its task.** It holds its last page's `after`; when a delivery's frontier names that process at a greater length, or ended while it holds no end record, it reads on from `after`, and again while the page's process says more was committed than its records reached.
- **A later process** in the frontier says the one shown has ended: the client reads the rest of it, and the later one from its start.
- **A slow client** is sent fewer documents and reads more at each, never with a gap. **One that lost its link** opens its watch again and reads on from its cursor. **One that opened late** reads from the start, or from the end backwards.
- **Following ends** at a page holding the process's end, or with the task: an ended task's document has no frontier, and its output is read, not followed.
