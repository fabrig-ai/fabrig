# output: status

2026-12-04. Where the tree's code lags or departs from [output.md](output.md).

- **Not yet:** 3 to 5: no step code cuts a process's output into chunks with their runs, keeps a head and a tail, leaves out what the hub can't take as a gap, or ends a process with its totals. [in flight: change 33601]
- **Not yet:** 2 to 7: no process of a job has a number, a label or a stream: the worker reads stdout for nothing, keeps stderr's tail alone for a failure's detail, tells the hub no output, and says a job gone with no regard to it; the job capability reads no `output.` bound. [in flight: change 33602]
- **Not yet:** 7: `output.head_bytes`, `output.tail_bytes` and `output.flush_ms` are no limits of temper's. [in flight: change 33600]
