# One unreadable item stays with itself: execution

The goals that carry [one-bad-item.md](one-bad-item.md) into the design and the code, in one milestone.

| Goal | Executes | Needs | Its walk | State |
|---|---|---|---|---|
| U1, a row that doesn't read fails only its own read: a get, scan, join or load answers *unreadable* by family, key and cause, never an empty page, through every decision's continuation, a task's erasure included; the store keeps serving, the engine logs it once and counts it in the census; faults of the files still stop the store, which answers every waiting request *stopped* and ends the process; temper's live loads likewise; `loads.md`, 1 changed to say so | `one-bad-item.md`, 2 | none | none: the store's focused fixtures are the proof | not started |
| U2, a start and a rehearsal name every row they can't read, up to 32, with the count past it, by a diagnostic walk after the first; the start still refuses | `one-bad-item.md`, 3 | U1 | none: the start's focused fixtures are the proof | not started |
| U3, a worker's record whose identity reads is refused alone: its identity read first and kept through a failed conversion, its attempt ended and fenced, then the record retired by today's messages, the channel and the worker's other runs untouched; `channel/layouts.md`, 5.3 changed to say so | `one-bad-item.md`, 4 | none | none: the worker link's focused suite is the proof | not started |
| U4, a bad part drops only itself, at every stage that reads it: a resume's kept parts, an answer's checkout, saved state and preparation parts | `one-bad-item.md`, 5 | U3 | none | not started |

## Order

U1 and U3 first, side by side: they are the two that take the most with them, and they touch different code. U2 after U1, in the same store. U4 after U3, beside the same channel.
