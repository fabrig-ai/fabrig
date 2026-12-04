# hook-output: status

2026-12-04. Where the design lags or departs from [hook-output.md](hook-output.md).

- **Design lags:**
  - 6.1 and 6.2: jig's `client/domain/contract/reads.md`, 1, has no read of a process's output, and a task's document lists no processes.
  - 6.3: `../client/pages/task.md`, 3, shows a job's task as its header and "Its tasks".
- **Design departs:**
  - 4.2: a job's answer goes once its output is kept, where the draft has it sent after its chunks, and the engine keeps nothing of an attempt once its answer is committed, though it is still its task's latest: so no record reaches the engine after its attempt's answer, and an engine answering busy never puts an answer ahead of its output (jig's `protocol/channel/output.md`, 4 and 5). The goal's designer, 2026-12-04, keeping the draft's intent, that the answer's commit finds its output committed.
  - 8, part 1: the bounds' figures are modelled from fabrig's hooks' code and test names, not taken from a run of each hook on a goal's branch, since none of the goal's agents runs a hook; the defaults stay section 10's, to be checked against the first closes the worker keeps (`../domain/worker/output.md`, 7 and 9). The goal's designer, 2026-12-04, a departure decided for the user, keeping the draft's intent that the bounds answer what the hooks print.
