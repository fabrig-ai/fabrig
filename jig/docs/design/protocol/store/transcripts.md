Contract: a task's transcript file in jig's store, its path, its frames and their layouts, its places in the map, and how it is written, cut, read and dropped; old stores, checkpoints and the previous and next releases of jig read the same files.

# The store: transcripts

A task whose turns began before the task logs keeps them in a file of its
own until it ends; every other task's turns go to its turns log
([`logs.md`](logs.md)), whose records are these frames' bodies. No file
is converted, and retention drops them as it drops a turns log.
`jig-protocol-store` builds it: `transcripts.rs` (paths, places),
`transcripts/frame.rs` (the frame), `transcripts/write.rs`,
`transcripts/cut.rs`, `transcripts/read.rs` and `transcripts/drop.rs`.
A frame's body is the core's `TurnRecord` in
`jig/crates/jig-protocol-store-core/schema/core-v6.schema`; its places are
the component's `Transcript` and `Attempt` in
`jig/crates/jig-protocol-store-families/schema/component-v3.schema`.

## A file per task

- **Its path** is `transcripts/<high>/<task>`: `<task>` the task's number
  as 16 lowercase hex digits, `<high>` the number shifted right by 12, as
  16 hex digits, so each directory holds at most 4,096 files. The name is
  derived: nothing lists the files.
- **A turn per frame,** appended in commit order:

```
length     u32 BE    the whole frame's bytes: 12 more than the body's
body       the core's TurnRecord at its layout: the turn's attempt and
           number, its spend, the last message it read, its time,
           whether it opens a window, and smith's turn as `transcript`
crc        u32 BE    CRC-32C of the body
length     u32 BE    as the first
```

  The lengths at both ends let the file be walked from either end.
- **The map keeps each transcript's places,** in the component's rows
  ([`keys.md`](keys.md)): `00 01 <task>`, `Transcript { length, window }`,
  its committed length and the offset of its current window's first
  turn; `00 02 <task> <attempt>`, `Attempt { first }`, each attempt's
  first turn's offset. A turn is found from its attempt's first turn by
  walking forwards.
- **Windows:** a frame whose turn opens a window moves the task's
  current window to it, in the same commit. A run that starts fresh
  opens a new conversation, whose first turn opens a window; the run
  proof's `Window` records whether it is closed.

## Written before its commit

For a commit with turns, every frame is encoded and checked against its
page's room first; no frame of a refused commit is written. Then the
component:

1. writes each turn's frame at its file's end, opening the file or
   creating it where it is missing; the end is the committed length plus
   the frames queued ahead and not yet durable;
2. syncs each file it wrote, and, for a file it created, the directory
   that holds it, and that directory's own for a directory it made;
3. submits the commit to skein-kv, with each transcript's new places
   among its operations;
4. answers committed once skein-kv has.

## After a crash

At open, before the root starts, the component reads the core's run
proofs, one for each live task ever claimed, and cuts each such task's
file to its committed length, syncing it: zero for a task with no places
yet; a missing file is left missing. Only a crash leaves bytes past a
committed length, since a failed commit stops the engine. After the cut
every file holds exactly its committed turns. An ended task's file is not
touched again. A rehearsal never cuts; an upgrade cuts once its copy
is checked, to the copy's committed lengths, which are its source's.

## Read back

- **Never past what is committed;** each frame handed on at the binary's
  layouts.
- **A frame that fails its lengths or its checksum,** or that its plans
  refuse, is unread: the read fails, and the core treats the transcript
  as one the agent cannot use.
- **Resuming** reads the current window from the turn the core names as
  its start; a window that starts at another turn is unread. A turn past
  a page's room is handed on cut, its fields and length without its
  bytes, alone in its page, so a window's read always moves on.
- **A cursor** into a transcript is an offset the component gives and
  takes back.
- **Read at the ceiling:** a stored frame's turn is judged against the
  core's built-in `transcript` bound, 33,554,432 bytes, never the
  runtime bound a start installs, which bounds only what a commit
  writes; so a frame written while that bound was larger still reads.
  A frame's size, against every bound, is its converted body's and its
  12 bytes of framing. Only a frame past the ceiling or past the page's
  bytes is unread.
- **A dropped transcript,** a task with no place row, reads as unread;
  a party's page of its activity carries each turn line without its turn.

## Dropped

Retention drops a task's transcript whole (`Write::DropTranscript`): the
commit erases the task's place row, and the component removes the file
and syncs its directory before it submits the commit. The attempts'
places are orphans from then on, erased a bounded number per later
commit. A crash before the commit leaves places whose file is gone,
which read as dropped; retention drops them again. Removing a missing
file is not a failure.

## Converted as read

An upgrade never writes a transcript: a frame keeps the layouts it was
written at and is converted each time it is read, by plans from the
registry's texts ([`layouts.md`](layouts.md)).

- **Two value types a frame,** each with no key range: its body, jig's
  frames' family's root, the core's `TurnRecord` (value type 9 of
  `jig-store-core`); and the turn its `transcript` holds, smith's
  frames' family's root, smith-transcript's `Turn` (value type 0). The
  body's layout names its held turn by family and type, so the turn
  moves by its own layout, never its holder's.
- **Heads:** the body's first two bytes are its layout's id, and the
  turn's first two, past the `transcript` field's length, its own. A
  frame is written with the binary's ids, mapped before the checksum; a
  turns log's record the same. Read, an id that is the binary's or whose
  plan keeps has its family's version written in its place; another
  planned id is converted by its plan, the turn within its field and the
  field's length written again; an id with no row, or a value its plan
  refuses, is a frame unread.
- **Before the registry,** a frame carries its families' versions (the
  body the core's 6, the turn smith-transcript's 7 or 8), and the stores
  at the floor hold registry rows of those layouts at those ids. A store
  holding such frames with no such rows is below the floor.
- **Every layout is held,** since no census counts frames: one with no
  plan refuses the open, none retires, none settles; a later one is
  planned in Read mode.
- **A read writes nothing,** converted or not.
