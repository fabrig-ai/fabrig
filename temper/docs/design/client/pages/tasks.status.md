# tasks: status

2026-12-04. Where the tree's code lags or departs from [tasks.md](tasks.md).

- **Not yet:** 1.1: the Tasks page's cursor traversal is not a shared reader [in flight: change 33360].
- **Not yet:** 1.1: the census does not refresh on a change only to the watch's live tail [in flight: change 33366].
- **Design departs:** 1: the single phase rule takes a behavior-preserving extraction in Jig's core and shared domain vocabulary. Its former private location could not serve the client. Nothing changes in the census behavior, wire, store or worker.
- **Design departs:** 2 and 3: a kind that never appeared in a received summary has no known mark; draw a neutral dot. The job worker spec and opaque success result are not in the task document. Show the facts the client can verify, not an inferred hook path, a task's budget deadline misidentified as the worker's, or an invented result.
