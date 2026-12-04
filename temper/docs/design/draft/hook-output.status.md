# hook-output: status

2026-12-04. Where the design lags or departs from [hook-output.md](hook-output.md).

- **Design lags:**
  - 3 and 4.1: `../protocol/tooling.md`, 2 and 6, and `../domain/worker/jobs.md`, 1 and 4, keep a command's stderr tail alone, for a failure's detail, and read stdout for nothing; no process of a job has a number, a label or chunks.
  - 6.3: `../client/pages/task.md`, 3, shows a job's task as its header and "Its tasks".
- **Design departs:** 4.2: a job's answer goes once its output is kept, where the draft has it sent after its chunks, and the engine keeps nothing of an attempt once its answer is committed, though it is still its task's latest: so no record reaches the engine after its attempt's answer, and an engine answering busy never puts an answer ahead of its output (jig's `protocol/channel/output.md`, 4 and 5). The goal's designer, 2026-12-04, keeping the draft's intent, that the answer's commit finds its output committed.
- **Design departs:** 6.1: a task's document carries where its run's output has reached, the process last kept, its length and whether it ended, and lists no processes: each attempt's processes, with their labels, lengths, ends and gaps, are a read of their own, paged from the places, and come with each page of a process's output (jig's `client/domain/contract/output.md`, 2 to 4). The engine makes a live document from its memory, which holds a task's run proof and none of its places, and a job's processes across its retries can outgrow a document's bounds. The goal's designer, 2026-12-04, keeping the draft's intent: a client lists every process with those facts, and the document's change as each chunk is kept tells a watcher to read on.
- **Open:** of section 10, the bounds' defaults and a pass's output. The output log's number and its horizon went as recommended: `2^63 + task`, and with the turns (jig's `protocol/store/output.md`, 1 and 5).
