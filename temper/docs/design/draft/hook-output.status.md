# hook-output: status

2026-12-04. Where the design lags or departs from [hook-output.md](hook-output.md).

- **Design lags:**
  - 3 and 4.1: `../protocol/tooling.md`, 2 and 6, and `../domain/worker/jobs.md`, 1 and 4, keep a command's stderr tail alone, for a failure's detail, and read stdout for nothing; no process of a job has a number, a label or chunks.
  - 4.2: jig's `domain/hosts/hub.md`, 9, and `protocol/channel/records.md`, 4, have a job report nothing until its answer; no `output` record crosses the link.
  - 6.1 and 6.2: jig's `client/domain/contract/reads.md`, 1, has no read of a process's output, and a task's document lists no processes.
  - 6.3: `../client/pages/task.md`, 3, shows a job's task as its header and "Its tasks".
- **Open:** of section 10, the bounds' defaults and a pass's output. The output log's number and its horizon went as recommended: `2^63 + task`, and with the turns (jig's `protocol/store/output.md`, 1 and 5).
