# hook-output: status

2026-12-04. Where the design lags or departs from [hook-output.md](hook-output.md).

- **Design lags:**
  - 3 and 4.1: `../protocol/tooling.md`, 2 and 6, and `../domain/worker/jobs.md`, 1 and 4, keep a command's stderr tail alone, for a failure's detail, and read stdout for nothing; no process of a job has a number, a label or chunks.
  - 6.1 and 6.2: jig's `client/domain/contract/reads.md`, 1, has no read of a process's output, and a task's document lists no processes.
  - 6.3: `../client/pages/task.md`, 3, shows a job's task as its header and "Its tasks".
- **Design departs:** 4.2: a job's answer goes once its output is kept, where the draft has it sent after its chunks, and the engine keeps nothing of an attempt once its answer is committed, though it is still its task's latest: so no record reaches the engine after its attempt's answer, and an engine answering busy never puts an answer ahead of its output (jig's `protocol/channel/output.md`, 4 and 5). The goal's designer, 2026-12-04, keeping the draft's intent, that the answer's commit finds its output committed.
- **Open:** of section 10, the bounds' defaults and a pass's output. The output log's number and its horizon went as recommended: `2^63 + task`, and with the turns (jig's `protocol/store/output.md`, 1 and 5).
