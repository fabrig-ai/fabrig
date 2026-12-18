Contract: the deployment directory's layout, its generations, how a build opens, upgrades, switches and goes back, and the commit numbering every store keeps; old stores and the previous and next releases of jig open the same directory.

# The store: opening and generations

`jig-protocol-store` builds it: `open.rs` (the checks at open),
`generations.rs` and `directory.rs` (the directory, `active`, strays, the
first start), `upgrade.rs` and `upgrade/` (the copy, the registry's
commit and the jobs, the check, the switch), `rehearsal.rs` and
`rehearsal/`, `back.rs`, `commits.rs`, and `owners.rs` and
`owner_set.rs` (the owner sets). The manifest is the component's
`Manifest` in
`jig/crates/jig-protocol-store-families/schema/component-v3.schema`. The
words each refusal carries are
[`jig/crates/jig-protocol-store/refusals.md`](../../../../crates/jig-protocol-store/refusals.md).

## The directory

The deployment's directory, which nothing but the store writes:

```
<deployment>/
├── active          the active generation's number: decimal digits, no leading zero, and a newline
├── restore         an outstanding restore's intent, resolved before active (checkpoints.md)
├── generations/
│   ├── 7/          the previous generation, kept until the next switch
│   │   ├── store/      skein-kv: snapshot, log segments, task logs in logs/
│   │   ├── secrets/    the secrets' store: the directory 0o700, its files 0o600
│   │   └── manifest    what made this generation
│   └── 8/          the active one, as 7
├── checkpoints/    checkpoints, each laid out as this directory (checkpoints.md)
└── transcripts/    one file per task, in directories by the task's number
```

- **Generations.** The two maps live in numbered generations; `active`
  names the one a start opens. At most the active generation and its
  previous (`active` less one) stand; every other entry of
  `generations/` is a stray. Two generations may share a file under two
  names, which neither writes again. Transcripts sit outside the
  generations: an upgrade keeps their tree, a restore replaces it.
- **`active`** is read whole, at most 21 bytes; anything but a
  generation's number and a newline refuses, `Generations::Unreadable`.
  It is replaced by io's durable replace only, expecting the digest of
  the `active` the open read, so only the start that planned from a
  generation switches from it. No `active` names a generation before it
  is whole: its maps, their directories and its manifest are synced
  before the rename.
- **The manifest,** a file per generation, written by io's durable
  replace into the generation's directory before `active` names it, and
  never changed. It names the generation and the one it was upgraded
  from (none for a first start's or a restored generation's); each
  owner's levels before and after; each kept family's count of records
  before and after the registry's commit and the jobs, by name, in the
  owner sets' order (reported, never judged); the last commit of each
  map when it was written; and the wall time it was written. An ordinary
  open reads none; going back and resolving a restore do. It is the
  operator's record of what an upgrade did.
- **A first start** is a directory with no `active`, and none of
  `store/`, `secrets/` and `transcripts/` at its top. A `generations/`
  holding only a `1/` whose `store/` and `secrets/` hold no file (beside
  at most its manifest or the manifest's temporary) is a first start a
  cut stopped before `active` named it: it is removed, with any
  temporary left beside `active`. A `generations/` holding anything else
  with no `active` is refused, `Generations::Unnamed`, and left as it
  is; a `checkpoints/` holding anything is refused,
  `Generations::Checkpoints`. The start makes `generations/1/` with its
  empty `store/` and `secrets/` and its manifest, writes `active` as
  `1` expecting no file there, then makes `transcripts/`. The maps are
  empty: the root's first commit writes the format and floor rows
  ([`records.md`](records.md)).
- **The layout before generations** (`store/`, `secrets/` or
  `transcripts/` at the top, and no `active`) is a store from an older
  build. It is refused, `OlderBuild` with `Older::Directory`, before
  anything is written, and left untouched; its words tell the operator
  to move the three out together and start again, a first start.

## An open

1. **The lock:** io's `Lock` on the deployment's root, held as long as
   the process. `Busy` refuses, `Generations::Busy`: two starts never
   copy, remove or switch beside each other. Once locked, an
   outstanding restore intent is rolled forward before `active` is read
   ([`checkpoints.md`](checkpoints.md)).
2. **`active`** is read; with none, a first start, or a refusal as
   above. The active generation's `store/` and `secrets/` must stand, or
   `Generations::Missing { generation }`.
3. **The stores open** and skein-kv recovers each: the snapshot, then
   the log's longest valid prefix. The format row, the floor, the
   registry and the deployment's header are read and checked
   ([`records.md`](records.md), [`layouts.md`](layouts.md)). Every
   refusal of levels, floor, versions, layouts and deployment comes
   here, and nothing has been written but skein-kv's recovery.
4. **The strays are removed,** only once the active generation has
   opened and nothing refuses: every entry of `generations/` but the
   active and its previous, any temporary beside `active`, each
   checkpoint temporary in `checkpoints/` (never a checkpoint), and,
   with no intent standing, a restore's leftover trees. A directory is
   emptied deepest first, then its parent synced. A start never removes
   the active generation or its previous.
5. **`transcripts/`** is made where it is missing.
6. **The rest of the open** cuts each run proof's transcript to its
   committed length ([`transcripts.md`](transcripts.md)) and takes the
   installation's identifier the store holds in place of the one the
   shell drew. A store the open must write before serving (a binary
   layout to register, an order to write, a job pending) is upgraded in
   a new generation instead (below).
7. **Secrets are served** to the protocol layer's other components only
   once the start's wires commit is durable, at every start, never
   before.

## Commits and their numbers

- **Numbers are shared.** The journal numbers the root's commits, and
  skein-kv numbers its own from one, across restarts. Every root commit
  is one skein-kv commit with the same number. Nothing else writes the
  store but the upgrade, before the root starts, whose last commit
  writes the header with its own number, and a host's last commit, after
  the root has drained, numbered next after the root's last, whose
  writes save the header with that number. The component checks the
  numbers as it submits, and stops on a mismatch.
- **The deployment's header names the last commit:** every writing
  decision saves it. At open, skein-kv's recovered last commit must
  equal it, or the open refuses, `Numbers`.
- **A commit is whole:** a key written more than once in one commit
  becomes its last write, and skein-kv applies a commit whole. A copy
  puts under its second key the bytes the map holds under its first as
  the commit found it; a first key the map does not hold fails the
  commit. A turn's save becomes a frame in its task's file, synced
  before the commit that names it.
- **A failed or refused commit stops the engine;** the next process
  opens the store, which recovers. The engine never carries on over a
  store that recovered beneath it.

## Upgrading a copy

When the open must write before serving, from the active generation
`A` to `A + 1`. No record is rewritten but by the registry's commit, a
job or the last commit.

1. **Plan** over `A`: layouts planned, owner sets checked, header
   decoded and checked, room against the limits; every refusal comes
   here. Then `A`'s stores close, and `A - 1`, where one stands, is
   dropped: renamed to `generations/dropped`, `generations/` synced,
   then removed as a stray. Removing a name removes no file `A` shares.
2. **Link and copy** `A`'s `store/` and `secrets/` into
   `generations/A + 1/`, each directory 0o700 and durable as io makes
   it. `A`'s `snapshot`, each log segment but the newest, and each task
   log are given a second name by a hard link; the newest segment, any
   other file of `store/` and the whole of `secrets/` are copied, each
   file created exclusively 0o600 and synced. A link the file system
   refuses (`Permission`, `TooManyLinks`, `Reach` or `Other`) is that
   file copied instead. Then `A + 1`'s `store/`, `secrets/` and
   `generations/` are synced. The generations may share files because
   skein-kv replaces its `snapshot` by a rename and starts a new segment
   at every open, never writing an older one again; a task log is the one
   shared file `A + 1` writes again, only past `A`'s extent of it, which
   `A` reads as garbage.
3. **Open the copy** and check it as step 3 of an open does; no
   transcript is cut.
4. **The registry's commit, then each pending job** in order, then one
   last commit of the store's own, which writes the format row's levels
   and versions at the binary's and the deployment's header naming that
   commit's number. The numbering carries on from `A`'s. Nothing else
   is written, and no transcript.
5. **The check,** writing nothing: every row of the core's live ranges
   and of the census's ended read positions decodes by the binary's
   codecs within the deployment's limits, its key its record's, and
   each file of the copy's secrets' store is a regular file, private to
   the service's user, with one link. The first failure refuses,
   `Check`.
6. **The open answers `Opened` with `pending`.** The root restores from
   the copy and asks for the switch once its restores are whole; until
   then nothing leaves the process (no secret served, no run adopted, no
   connector reaching its system, no transcript written or dropped).
7. **The switch,** once every commit before the ask is durable: the
   manifest written, expecting no file there, then `active` replaced to
   name `A + 1`. One rename, never two standing for one. The start's
   wires commit follows at once: `A + 1`'s first commit of its own,
   past the manifest's position.

A refusal or failure before the switch's rename leaves `A` active and
unchanged and `A + 1` a stray; the next start begins again from a fresh
copy. A switch that failed after its rename may leave `A + 1` active,
whole and checked, which the next start opens.

## Going back

- **To the previous generation:** `Store::back` takes the lock, rolls an
  outstanding restore forward, reads `active` and `A + 1`'s manifest,
  opens `A + 1`'s store (skein-kv's recovery alone writes) and compares
  its last commit with the manifest's. Equal, it replaces `active` to
  name `A`; `A + 1` is then a stray, and the next start opens `A` as it
  was, cutting the transcripts to `A`'s lengths. Past it, or with no
  previous generation or no manifest, it refuses (`Committed`,
  `NoPrevious`, `Unreadable`, or `Busy`) and changes nothing: the
  upgraded generation has made commits of its own, which may have acted
  beyond the store. A restored generation names no predecessor, so going
  back refuses it `NoPrevious`.
- **Past the first commit,** the previous build is started over the
  store as it stands: it plans the newer build's layouts to keep their
  values, or refuses by value type and count, changing nothing
  ([`layouts.md`](layouts.md)); a checkpoint taken before the newer build
  started is then the way back.
- **A rehearsal** never writes the directory it is given: it refuses a
  directory holding `restore` (`Generations::Unfinished`), copies
  `active`'s generation into a scratch file by file (or, for the
  openings alone, links what it can), and opens the scratch as a start
  does, with its owner sets, never cutting a transcript, running the
  plan, the copy, the registry's commit, the jobs and the restores. It
  decodes every record of the store and every frame by its layout's
  text, naming the first that does not decode, and answers the wires and
  workers' openings `A` keeps.

## Power loss

Every write, sync, link and rename is a cut point. After each, the next
start opens one whole generation: the old, untouched, with the partial
one removed, or the new.

| Cut during | What the next start finds | What it does |
|---|---|---|
| a first start, before `active`'s rename | no `active`; at most `generations/1/` and a temporary | removes both; a first start |
| a first start, after `active`'s rename | `active` lost with its directory's sync, or `1` | as above, or opens 1 and makes `transcripts/` |
| removing strays | part of a stray | removes the rest |
| the drop of `A - 1`, before its rename | `active` is `A`; `A - 1` whole | upgrades again, its plan dropping `A - 1` |
| the drop, after its rename | `active` is `A`; part of `generations/dropped` | removes the rest as a stray; upgrades again |
| a link or copy, the registry's commit, a job's commit, the last commit, the check, the manifest, the restores before the switch | `active` is `A`; `A + 1` partial or whole | removes `A + 1`, whose names alone go; upgrades again from a fresh copy |
| the switch, before its rename | `active` is `A` | as above |
| the switch, after its rename | `active` is `A`, or `A + 1` whole | as above, or opens `A + 1` |

A read writes nothing, converted or not: a cut anywhere in a read leaves
every file as it was.

## Owner sets and levels

- **Owner sets are data** the shell hands the component's open, beside
  its limits and its build's name: for each owner whose records the
  store keeps (`Owner`: skein, smith, jig, the application, upstream
  first), its families, their value types, its jobs and its level, the
  generated modules' constants and no function.
- **The real sets:** `SKEIN_SET` (skein's OAuth records, in the secrets'
  store) and `SMITH_SET` (smith's transcript turns, in the frames), each
  at level 0; jig's `JIG_SET` at level 6, which `jig-protocol-accounts`
  builds from the store's `JIG_STORE_SET` by appending its
  `jig-accounts` family; and the application's own (temper's at 14).
  No binary moves a level.
- **Checked where admitted,** at every open, before the levels are
  compared, a failure refused `Set { owner }` before anything is
  written: one set per owner; at most 64 families in all, each name at
  most 64 bytes, since the manifest counts each; each family's key
  ranges ordered, non-empty, disjoint from every other family's in the
  same map and from the component's rows, within its owner's tag (the
  application's relative to it, and in the secrets' map relative to its
  prefix `[2, 0]`), each range's root a declaration of the family's
  `current`; the frames' families in jig's and smith's slots alone; at
  most one job spec family; the value types and jobs
  ([`layouts.md`](layouts.md)); and no cycle among the families' held
  texts.
- **A shell with no sets** writes no level and registers nothing;
  `Opened`'s `pending` is then false.
