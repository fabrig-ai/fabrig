# output: status

2026-12-04. Where the tree's code lags or departs from [output.md](output.md).

- **Not yet:** 1: the output log's number, the 2^62 bound and its place rows' key. 5: `Write::DropTranscript` dropping the output log, `Write::DropHistory` sweeping its places. 6: a checkpoint's copy of output logs. [in flight: change 33215]
- **Not yet:** 2: the output records in the core's family and vocabulary. 7: their value type, `KeptFamily.output`, registered and converted as read. [in flight: change 33217]
- **Not yet:** 1: the place row's record. 3: `Write::Output`, its place and its checks. 4: `Request::Output` and its answers. [in flight: change 33222]
- **Not yet:** 6: a rehearsal's decode of output logs' records. 8: the store's world over output logs. [in flight: change 33224]
- **Not yet:** 8: the core's world's story of a job's output dropped by the turns stage, which waits for the engine to write output (the hook-output milestone's `link` goal).
