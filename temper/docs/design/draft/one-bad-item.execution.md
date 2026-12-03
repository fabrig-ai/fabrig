# One unreadable item stays with itself: execution

The goals that carry [one-bad-item.md](one-bad-item.md) into the design and the code, in one milestone.

| Goal | Executes | Needs | Its walk | State |
|---|---|---|---|---|
| U1, a row that doesn't read fails only its own read: a get, scan, join or load answers *unreadable* by family, key and cause, the store keeps serving, the engine logs it once and counts it in the census; whatever does stop the store answers every waiting request *stopped* and ends the process; `loads.md`, 1 changed to say so | `one-bad-item.md`, 2 | none | none: the store's focused fixtures are the proof | not started |
| U2, a start names every row it can't read, up to 32, the rehearsal likewise, and `temper-engine store set-aside` and `put-back` keep one row beside the store | `one-bad-item.md`, 3 | U1 | none: the start's focused fixtures are the proof | not started |
| U3, a worker's record whose identity reads is refused alone: acknowledged as refused, its attempt ended with the engine's words, the channel and the worker's other runs untouched; `channel/layouts.md`, 5.3 changed to say so | `one-bad-item.md`, 4 | none | none: the worker link's focused suite is the proof | not started |
| U4, a bad part drops only itself: a resume's kept parts and an answer's parts | `one-bad-item.md`, 5 | U3 | none | not started |

## Order

U1 and U3 first, side by side: they are the two that take the most with them, and they touch different code. U2 after U1, in the same store. U4 after U3, beside the same channel.
