Contract: a checkpoint's name, layout and record, and a restore's names, intent and roll forward on disk; a checkpoint taken by one release of jig is held, removed and restored by another, and a restore a crash cut short is finished by the next open of any release.

# The store: checkpoints and restoring

A checkpoint is a deployment's state at one commit, taken by the serving
store at a short barrier in its ordered work, or over a stopped
deployment, mostly by hard links, never changed once made, and laid out
as a stopped deployment's directory ([`opening.md`](opening.md)).
Restoring one over a stopped deployment takes a safety checkpoint, stages
the next generation and a transcript tree, writes an intent, and rolls it
forward. `jig-protocol-store` builds it: `checkpoints.rs` and
`checkpoints/` (naming, selection, taking, transfer, retention, sweep),
`checkpoint_open.rs`, `restoring.rs` and `restoring/` (staging, the roll
forward, removal), and `restore.rs`. The records are the component's
`Checkpoint`, `CheckpointFile`, `Manifest` and `RestoreIntent` in
`jig/crates/jig-protocol-store-families/schema/component-v3.schema`. The
refusals' words are `CheckpointRefusal::words` and
`RestoreRefusal::words`.

## A checkpoint's name

- **`<C>-<suffix>`** under `<deployment>/checkpoints/`: C, the last main
  commit at the cut, as 20 decimal digits, then `-`, then the suffix as
  16 lowercase hex digits, the first eight bytes of the request's
  16-byte `draw` read big-endian. `CheckpointName { store, suffix }`
  formats and parses it; a name of any other form is no checkpoint's.
- **Two may record the same C;** the suffix keeps them apart, and
  nothing orders by it.
- **Its temporary** is `<name>.skein-<16 hex>` in `checkpoints/`, the
  last eight bytes of `draw`. A name of that form is a checkpoint
  temporary, which every open's sweep removes; a checkpoint's own name
  is never swept.

## Its layout

`checkpoints/` sits beside `generations/`, made `0o700` by the first
checkpoint. A checkpoint inside it:

| Path | Holds |
|---|---|
| `active` | `1` and a newline |
| `generations/1/store/` | the store's snapshot and the segments recovery reads through C; `logs/`, with each payload log the map at C names an extent of |
| `generations/1/secrets/` | the secrets' store's snapshot and segments through its position at the cut, the directory `0o700`, its files `0o600`, each with one link |
| `generations/1/manifest` | a fresh manifest (below) |
| `transcripts/` | the transcript files the map at C names places of |
| `checkpoint` | its record |

- **Left out:** a snapshot still being written, a durable replace's
  temporary, a segment no hold names, bytes past what the map at C
  names, a log or transcript no row at C names, every other generation
  and checkpoint; and the configuration, the programs' logins and the
  workers' own state, as a backup holds none of them.
- **Never changed once in place.** A file still appended to is copied
  up to its length at C, never linked. An open writes the directory it
  opens, so a checkpoint is opened only through a copy of it.
- **How each source is taken:**

| Source | Taken |
|---|---|
| the store's snapshot, and each segment skein-kv's hold names with no end | linked: skein-kv never writes a sealed segment or a named snapshot again |
| the store's segment the hold names with an end | copied up to that end |
| the secrets' store's snapshot and segments | copied, each sealed one whole and the newest up to its end |
| a turns log (`2 × task + 1`) whose task has no run proof at C | linked: nothing appends to an ended task's turns |
| every other turns log, every history log (`2 × task`), every output log (`2^63 + task`) | copied up to its extent at C |
| a transcript whose task has no run proof at C | linked |
| a transcript whose task has one | copied up to its committed length |
| a transcript whose file is missing | left out, recorded `missing`: reads answer it as dropped |

  A link the file system refuses is that file copied, and counted as a
  copy. Over a stopped deployment every segment is sealed, so each is
  linked. Copies are made `0o600` in chunks of at most 1 MiB and synced.

## Its record and manifest

- **`checkpoint`,** written by io's durable replace expecting no file:
  a `Checkpoint` naming C (`store`), the secrets' store's last commit at
  the cut, when it was made (`made`, wall time at the barrier, in the
  manifest's unit), the component's build name, the format row's
  deployment and levels at C, and its files, at most 65,536 (`FILES`),
  in the order made.
- **A `CheckpointFile`** is a part (1 snapshot, 2 segment, 3 log,
  4 transcript, 5 the secrets' snapshot, 6 a secrets' segment), a number
  (a segment's first number, a log's number, a transcript's task; 0 for a
  snapshot), the bytes the checkpoint's file holds (for a log, its
  extent at C), and a way (1 linked, 2 copied, 3 missing). Its path
  follows from part and number: under `generations/1/store/`, skein-kv's
  path under `store/logs/`, a transcript's path
  ([`transcripts.md`](transcripts.md)), under `generations/1/secrets/`.
- **A linked log's file may be longer than its extent:** bytes a crash
  left past it are garbage that recovery and every read skip. Its record
  still says the extent.
- **The manifest** is written afresh: generation 1, from none, before
  and after both the levels at C, counts empty, `store` C, `secrets` the
  secrets' store's position, `written` the record's `made`. Retention
  orders by it, reading a small file, never the record.

## Taking one

- **Asked** by `Request::Checkpoint { owner, draw }`, answered
  `Checkpointed` (its name, the secrets' position, files linked and
  copied, bytes copied, the pause, the time taken, the bytes only it
  holds, and older checkpoints removed or skipped) or
  `CheckpointRefused`. One at a time; `Unavailable` before `Opened`,
  after a close or stop has begun, or over a memory store.
- **The barrier:** the request's turn comes once each commit accepted
  before it is durable, with its frames synced and drops done. Both
  stores are held (skein-kv's `Hold`) in one step; the map at C is read
  a page at a time for the run proofs' tasks, the transcripts' places
  and the logs' extents; later commits wait meanwhile, and then go on
  while the checkpoint's own file lane links and copies.
- **Holds** keep each selected file under its name until the last link
  and copy: skein-kv's on both stores, and the component's on a
  transcript a drop would remove, which is deferred until the release.
- **In place:** the manifest, `active` and the record written, the
  temporary synced, then renamed to its name and `checkpoints/` synced.
  A cut before the rename leaves a temporary, never part of a
  checkpoint under its name.
- **Kept:** the newest `checkpoints.keep` by their manifest's `written`,
  then by name, the new one always among them; at most 256 read at once.
  Each older one is removed under its own lock, its tree deepest first,
  then its name; one whose lock is held or whose manifest cannot be read
  is left, counted as skipped. Removing a name frees no file another
  checkpoint or the live store links.
- **A failure** releases the holds, removes the temporary, and answers
  `CheckpointRefused`; the engine goes on serving. A failure after the
  rename leaves the checkpoint in place.
- **Over a stopped deployment:** `Request::Open` with purpose
  `Checkpoint` opens as a start does through recovery and the open's
  checks, but refuses a directory with no `active`
  (`Unready::Empty`) and a store the open must upgrade
  (`Unready::Upgrade`), writing nothing but recovery's; then the request,
  then `Close`, all under the deployment's lock.

## Readers and removal by name

- **A reader holds the checkpoint's lock,** io's `Lock` on its directory,
  for as long as it reads: `Request::HoldCheckpoint` (answered
  `CheckpointHeld`, the lock kept until `Close`).
- **`Request::RemoveCheckpoint`** locks it and removes its tree and
  name. Neither needs an open; each refuses `InUse` when the lock is
  held and `Missing` for a name `checkpoints/` lacks. Retention and a
  removal never meet on one checkpoint.
- **A first start refuses a `checkpoints/` holding anything**
  (`Generations::Checkpoints`), and changes nothing.

## Restoring

`Request::Restore { owner, root, name, draw }`, over a stopped
deployment, needing no open, answered `Restored` (the checkpoint, the
safety checkpoint, the generation `active` now names, files linked and
copied, bytes, time) or `RestoreRefused`.

1. **Locked:** the deployment's lock throughout; the source's, as
   `HoldCheckpoint` takes it, before the safety checkpoint, so retention
   skips it; the safety checkpoint's once in place. Let go in reverse on
   every answer.
2. **The source read:** its record and manifest decoded, else
   `Unreadable`; its deployment compared with the format row's, else
   `Deployment`. Only the files its record lists are read.
3. **A safety checkpoint** taken over the stopped deployment with the
   request's `draw`; its open resolves an outstanding intent first, and
   refuses as that open refuses (`Open`), its checkpoint as a checkpoint
   does (`Safety`). Undoing a restore is restoring the safety checkpoint.
   The open refuses a store ahead of the build or one it must upgrade,
   so a restore runs with a build at the deployment's levels; the staged
   generation holds the source's format row and registry at the source's
   levels.
4. **The staged generation,** `generations/<N + 1>/`, N the number
   `active` named: any entry there removed first; then the source's
   snapshot and segments linked; a log the checkpoint linked and whose
   file's length is its record's linked, every other log copied up to
   its record's length (the restored store appends past it); the secrets
   copied, `0o600` with one link. A file absent or shorter than its
   record says refuses `Staging`. Its manifest written afresh:
   generation N + 1, from none, before and after both the source
   manifest's after, counts empty, the record's `store` and `secrets`.
   With no `from`, going back refuses it `NoPrevious`. All synced
   deepest first, then `generations/`.
5. **The staged tree,** `transcripts.staged/`, `0o700`: each transcript
   the record lists linked (way 1), copied up to its length (way 2) or
   left missing (way 3); synced deepest first, then the top.
6. **The intent,** `restore`, written by io's durable replace expecting
   no file, once both are staged and synced: `RestoreIntent` naming the
   staged generation, the digest of `active` as read, the source and the
   safety checkpoints' names, and when it was made. Until it is durable
   nothing live has changed.
7. **Rolled forward,** each step durable before the next: `transcripts/`
   renamed to `transcripts.aside/`; `transcripts.staged/` renamed to
   `transcripts/`; `active` replaced, expecting the intent's digest, to
   name N + 1; `restore` removed; `transcripts.aside/` removed. Then
   `Restored`. Generation N stays as N + 1's previous by number until an
   upgrade drops it; nothing names it again.

A failure before the safety checkpoint changes nothing; while staging,
the staged files are removed where they can be, leaving strays, and
nothing live has changed; after the intent (`Interrupted`) the intent
stays and the next open rolls forward.

## An intent at open

Every open, of either purpose, and going back, resolves an outstanding
`restore` once it holds the deployment's lock and before it reads
`active`. From what stands, `transcripts.staged/` (s),
`transcripts/` (t), `transcripts.aside/` (a), and `active`, whose digest
is the intent's (d) or which names the intent's generation (g):

| s | t | a | `active` | Goes on from |
|---|---|---|---|---|
| yes | yes | no | d | renaming `transcripts/` aside |
| yes | no | yes | d | renaming the staged tree into place |
| no | yes | yes | d | replacing `active`, once the intent's generation's manifest is read and names it |
| no | yes | yes | g | removing `restore` |

Anything else, or an intent that does not decode, refuses
`Generations::Unmatched` and changes nothing. With no intent standing,
`transcripts.staged/`, `transcripts.aside/` and the intent's temporary
are strays. A rehearsal never rolls forward: a directory holding
`restore` refuses it, `Generations::Unfinished`. So after any cut the
next open finds one matching pair: the old maps with the old transcripts,
or the restored maps with the restored transcripts.

## Refusals' words

| Refusal | Words |
|---|---|
| `InProgress` | checkpoint in progress |
| `Files` | more than 65536 files to take |
| `Unrecognized` | an unrecognized file, PATH |
| `Vanished` | a selected file vanished, PATH |
| `Failed` | a file failed, PATH: ERROR |
| `InUse` | in use: its lock is held |
| `Missing` | no such checkpoint |
| `Unavailable` | the store is not serving |
| restore `Busy` | the deployment is in use by another process |
| restore `Unreadable` | the checkpoint's record can't be read, PATH |
| restore `Deployment` | the checkpoint is another deployment's |
| restore `Open` | the deployment does not open |
| restore `Safety` | the safety checkpoint was refused: WORDS, the checkpoint refusal's |
| restore `Staging` | staging failed, PATH: ERROR, and nothing live changed; the safety checkpoint is SAFETY |
| restore `Interrupted` | interrupted after its intent, PATH: ERROR; the next start finishes the restore; the safety checkpoint is SAFETY |

A path is relative to the deployment's directory, at most 128 bytes. A
restore's `Source` carries the checkpoint refusal's words; a `Staging`
with no error says PATH is shorter than its record says.
