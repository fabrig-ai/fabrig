# hook-output: status

2026-12-04. Where the design lags or departs from [hook-output.md](hook-output.md).

- **Design lags:**
  - 3 and 4.1: `../protocol/tooling.md`, 2 and 6, and `../domain/worker/jobs.md`, 1 and 4, keep a command's stderr tail alone, for a failure's detail, and read stdout for nothing; no process of a job has a number, a label or chunks.
  - 4.2: jig's `domain/hosts/hub.md`, 9, and `protocol/channel/records.md`, 4, have a job report nothing until its answer; no `output` record crosses the link.
  - 4.3: jig's `protocol/store/logs.md`, 1, gives a task two logs, bound below `2^63`; no output log, value type or place row.
  - 5: jig's `protocol/store/retention.md`, 6.1, and `protocol/store/logs.md`, 5, drop the turns log and transcript file alone.
  - 6.1 and 6.2: jig's `client/domain/contract/reads.md`, 1, has no read of a process's output, and a task's document lists no processes.
  - 6.3: `../client/pages/task.md`, 3, shows a job's task as its header and "Its tasks".
- **Open:** each point of section 10: the output log's number, the bounds' defaults, its own horizon and a pass's output.
