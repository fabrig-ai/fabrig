# One unreadable item stays with itself

Draft, 2026-12-03, on the user's word (12-02: "let's tackle this too";
12-03: "yes, write the draft"). The survey behind
[client-bounds.md](client-bounds.md) found that a client's one unreadable
record took its whole stream down, and that the same pattern lives at
other seams: one item a reader can't decode takes more than itself with
it, sometimes again and again. A check of those seams at main
b3e4b2ecc8 ([one-bad-item.notes.md](one-bad-item.notes.md)) ranks two
far above the rest: the engine's store, and a worker's channel. This
draft fixes those two, and two smaller cases beside the second.

## 1. In one page

- **The store wedges on one row.** A live read that meets a row it can't
  decode stops the store: the reader is told busy, every read and commit
  queued behind it, and every one after, gets no answer, and the engine
  process stays up. The design says such a row stops the engine
  (`jig/docs/design/protocol/store/loads.md`, 1); the code leaves a
  live engine that answers nothing that needs its store, with nothing to
  say so. A row past a limit lowered at a redeploy, a conversion's
  fault or a writer's bug is enough.
- **A row past a read's bound looks absent.** A read that meets one is
  answered with an empty page, which a walk such as a task's erasure can
  take as no rows left.
- **A start meets an unreadable row and stops,** naming the first, and
  every restart meets it again. A rehearsal finds one per run. The ways
  out are a limit that reads it, the previous build, or a checkpoint,
  which loses everything since.
- **A worker's channel replays its own refusal.** A record the engine
  can't decode or convert closes the worker's channel. The worker dials
  again and resends what the engine hasn't acknowledged, the same record
  first among them, so every new channel closes too. Every run on that
  worker stalls until the worker is restarted, which also drops the good
  records it held. A redeploy's mixed builds are the likeliest cause
  (`jig/docs/design/protocol/channel/layouts.md`, 5.2: "a redeploy's
  order costs refusals").
- **The rule this draft sets:** an item that doesn't read is refused to
  whoever asked for it, by name, with why, and nothing else is refused
  with it. It is never taken as absent: a decision that needs it isn't
  made. What still stops a whole store, start or channel is what makes
  the rest untrustworthy: a failed write or sync, a store's files, a
  start that can't build its state, a frame whose identity can't be read.
- **Four parts:** a row fails only its own read, and is never taken as
  absent (2); a start names every row it can't read (3); a worker's
  record is refused alone (4); a bad part drops only itself (5). The
  client's seams wait for client-bounds' goals (6).

## 2. A row that doesn't read fails only its own read

- **Today.** `loads.md`, 1: "A row that does not decode stops the engine,
  as a failed commit does: the store holds bytes it did not write, or
  that broke since." In the code a get, a scan or a join that meets one
  sets the store stopped (`jig/crates/jig-protocol-store/src/loads.rs`,
  its `corrupt`), the reader's answer becomes busy
  (`jig/crates/jig-domain-core/src/reads.rs`), and the store's stopped
  guard drops every ordinary request after it without an answer
  (`jig/crates/jig-protocol-store/src/lib.rs`). The process stays up,
  its commit credit runs out
  (`temper/crates/temper-engine-service-component/src/engine.rs`), and
  nothing tells an operator why.
- **Now: the read alone is refused.** A get, a scan, a join or a load
  that meets one row whose bytes the store read whole, but whose typed
  value or key doesn't decode, or which is past the reader's bound,
  answers its own reader *unreadable*, naming the row's family and key
  and the cause, as the start's diagnostic already does
  (`jig/crates/jig-protocol-store/src/restore/diagnostic.rs`). The store
  stays open and serves every other read and commit. The row stays where
  it is, untouched. A commit that copies it copies its bytes as they
  are (`jig/crates/jig-protocol-store/src/commits.rs`, its `copy`), and
  the copy is refused as the original is.
- **Never absent.** Today a read past its bound is answered with an
  empty page (`jig/crates/jig-protocol-store/src/view.rs`, its `fail`),
  and a task's erasure takes an empty last page as its rows gone
  (`jig/crates/jig-domain-core/src/routing/task/erase.rs`). Now every
  such read is *unreadable* too, carried as itself through every
  decision's continuation, the erasure's walk included: a decision whose
  load meets it isn't made, and a walk stops there, saying why.
- **Why serving on is safe.** Such a row is a fault of what wrote it or
  of what reads it now, not of the store's files: skein-kv replays only
  whole, checked frames (`skein/crates/skein-kv/src/store.rs`), so a cut
  write never leaves half a row. No write reads it. What does say the
  files are wrong stays fatal (below).
- **What the reader does with it:**
  - *a person's read* ends with an answer saying the item couldn't be
    read, which the client shows in the item's place. It is not busy,
    which invites the same read again;
  - *a decision's load* refuses the decision. Where a task asked, the
    task is held with the engine's words, as other refusals hold one;
  - *the engine's own loads* (temper's forge records, settings, a goal's
    words) refuse what needed them, by the paths a refused load takes
    today (`temper/crates/temper-engine-domain/src/store_route.rs`),
    and the engine keeps serving.
- **The engine says it.** Once per row per process, a line in the
  engine's log: the family, the key, the cause, and what would read it
  (the bound and its setting, or the build), as the start's refusal
  names a bound to raise (`loads.md`, 1). The rows refused since start
  are counted where the store's census is, which `temper ctl` reads.
- **What still stops the store:** a failed or refused commit, a write or
  sync that fails or stalls (`jig/docs/design/protocol/store/commits.md`,
  1), a store whose files can't be opened, and what says the files
  themselves are wrong: a task's history missing its place, a log frame
  that doesn't read, extents that disagree
  (`jig/crates/jig-protocol-store/src/view/fetch.rs`). Then every
  request waiting on it, queued or arriving later, is answered
  *stopped*, and the process ends, as `commits.md` says. A stopped store
  under a live process is a bug, asserted.
- **temper's own rows likewise.** A live load of temper's application
  rows that meets one it can't decode stops temper's routes today
  (`temper/crates/temper-engine-service-vocabulary/src/store/route.rs`,
  its `page_failed`). Now it answers its reader alone, as above; a
  starting load still refuses the start (3).
- **Tested,** in focused, in the store's fixtures
  (`jig/crates/jig-protocol-store/src/tests/gets.rs`,
  `jig/crates/jig-protocol-store/src/tests/readers.rs`): one row that
  doesn't decode between two good ones, and one past a lowered bound. A
  read of each is answered *unreadable*, naming it, never an empty page.
  A good read and a commit queued behind it are answered; later reads
  and commits work; the store never stops. A task's erasure that meets
  one stops, saying why, and erases nothing past it. A failed commit
  still stops the store, answers every waiting request *stopped* and
  ends the process.

## 3. A start names every row it can't read

- **Today.** A restore page that meets a row it can't decode is refused,
  the store stops (`jig/crates/jig-protocol-store/src/restore.rs`), and
  the engine exits 1, printing the first failure
  (`temper/crates/temper-engine-shell/src/lines.rs`). A restart meets
  it again. `temper-engine upgrade --check` reports the first failure on
  a scratch copy (`temper/crates/temper-engine-shell/src/commands.rs`),
  and dev's redeploys run it before they switch, so most such rows are
  met before a live start. Most, not all: on 11-18 a start refused for
  26 minutes over states a passing check had let through
  ([store-starts.md](store-starts.md)).
- **The start still refuses.** The engine's state is every row its start
  restores (`jig/docs/design/domain/engine/restart.md`); a start that
  skipped one would run on a state that isn't the one it wrote.
- **Now: it names them all.** A start, or a rehearsal, that meets a row
  it can't decode then walks the rest of the ranges it restores, as a
  diagnostic, by the store's own cursor rather than the restore's typed
  one: every row whose bytes it can read and whose value or key it
  can't decode, up to 32, each with its family, key, cause and what
  would read it, and the count past 32 where there are more. A fault in
  the files themselves (2) ends the walk where it is met, named. The
  start then refuses as today: the walk only reports, and the restore
  and its link checks stay what decides. The rehearsal's own scan,
  which runs before its restore
  (`jig/crates/jig-protocol-store/src/rehearsal/decode.rs`), reports the
  same way, so one rehearsal finds them all, not one per run.
- **Tested,** in focused, in the start's fixtures
  (`temper/crates/temper-engine-service-vocabulary/src/tests/store_route.rs`)
  and the rehearsal's: a store with two rows that don't decode, in two
  families; the start's refusal and the rehearsal's report name both.
  With 33, they name 32 and say one more.

## 4. A worker's record is refused alone

- **Today.** A body the engine can't decode, or whose conversion from the
  worker's layout is refused, closes the worker's channel
  (`jig/crates/jig-protocol-engine-workers/src/component.rs` and
  `component/conversion.rs`; `channel/layouts.md`, 5.3). The fleet loses
  the channel: every attempt it hosts goes adrift and its reads are asked
  again (`jig/crates/jig-domain-fleet/src/channel.rs`). The worker dials
  again and resends every turn, part and answer the engine hasn't
  acknowledged (`temper/crates/temper-worker-domain/src/route.rs`, its
  hello), and the fleet acknowledges only what it decoded
  (`jig/crates/jig-domain-fleet/src/turn.rs`, `attempt.rs`), so the same
  bytes close the next channel, without end. Graces and fences end the
  runs, not the resending.
- **The identity comes first.** The frame names the record's kind. A
  turn, a part, a run's answer and a job's answer each begin with
  fixed-width identities in the worker's layout: the run or job, the
  attempt, and the place among the attempt's turns, parts or answers
  (`jig/crates/jig-protocol-worker-wire/schema/worker-wire-v22.schema`).
  Today the whole record is converted from the worker's layout before
  it is handed up, and a failure loses all of it
  (`jig/crates/jig-protocol-worker-wire/src/convert.rs`). Now the engine
  reads that prefix first, in the layout the channel agreed, and keeps
  it through a decode or conversion that fails past it.
- **Now: a record whose identity reads is refused alone.** When the rest
  of its body doesn't decode or convert:
  - *its attempt ends first,* failed with the engine's diagnostic,
    `cannot read KIND from worker NAME: ...` (`channel/layouts.md`,
    5.3), and is fenced, by the paths a host's failure takes today: the
    run retries from the last turn the engine kept, or is held, saying
    why (`jig/crates/jig-domain-tasks/src/run.rs`). The engine cancels it
    on the worker, as it cancels any run or job
    (`jig/crates/jig-domain-host/src/hosted.rs`);
  - *then the record is retired,* by the message that retires its kind
    today: `TurnKept` a turn, `PartKept` the attempt's parts up to it,
    all already read or refused, and `Acknowledge` an answer
    (`jig/crates/jig-domain-host/src/turns.rs`, `answers.rs`). The hub
    never sends it again. If the retirement is lost and the record comes
    again, it is a fenced attempt's and retired as stale;
  - *the channel stays,* and every other run and job on the worker goes
    on.
- **No new message.** Ending, fencing, cancelling and retiring are
  today's. A layout whose records lack the identity prefix, or a worker
  that predates this, closes the channel as today; the engine and
  workers of one build talk to the previous build's as
  `channel/layouts.md` says.
- **What still closes the channel:** a record whose kind or identity
  can't be read, since nothing could be refused by name; and what closes
  it today at its opening, its terms and its liveness.
- **Tested,** in focused, in the worker link's suite
  (`jig/tests/worker-link/tests/suite/layouts.rs`, beside its
  rejected-turn fixture): a worker hosting two runs sends a turn whose
  body the engine refuses, then a part and an answer likewise, each
  past its identity, both in the engine's layout and in the previous
  build's. The channel stays open, the other run's turns go on, each
  refused attempt ends with the engine's words before its record is
  retired, and a redial resends nothing refused. A retirement lost and
  the record resent is retired as stale. A record whose identity can't
  be read still closes the channel.

## 5. A bad part drops only itself

- **Kept parts, at a resume.** A run resumed with the parts its last
  attempt kept drops every one of them when one doesn't decode or is past
  its bound, at each stage that reads them: the worker link's assignment
  (`jig/crates/jig-protocol-worker-link/src/translate.rs`), the worker's
  route (`jig/crates/jig-protocol-worker-agents/src/route.rs`) and the
  agent's (`smith/crates/smith-protocol-channel/src/component/receive.rs`).
  Now, where each part is framed on its own, only the bad one is dropped,
  at whichever stage meets it. The run keeps the others that pass smith's
  checks as it rebuilds the cut turn
  (`smith/crates/smith-domain/src/resuming.rs`), and plans afresh the
  work the dropped one held, as it does for a whole set today
  (`smith/docs/design/domain/turn-parts.md`). If the dropped one is the
  cut turn's own answer, which the rest hang on, the turn starts afresh,
  as today.
- **An answer's parts.** An answer whose one checkout, saved state or
  preparation part doesn't decode loses all its parts, at three stages:
  the conversion from the worker's layout
  (`jig/crates/jig-protocol-worker-wire/src/convert/up.rs`), temper's
  bounds check and its decoders
  (`temper/crates/temper-engine-service-component/src/workers.rs`). Now
  each of those optional parts is read on its own at each stage: only
  the bad one is lost, named in the engine's log line with its cause,
  and the answer keeps the others. An answer whose outcome doesn't read
  is refused whole, as today.
- **Tested,** in focused, beside the existing fixtures
  (`jig/crates/jig-protocol-worker-agents/src/tests/parts.rs`,
  `temper/crates/temper-engine-service-component/src/tests/workers.rs`):
  one bad part among good ones; the good ones arrive, the bad one is
  named. A resume whose cut turn's answer is the bad one starts the turn
  afresh.

## 6. Out

- **The client's seams** (client-bounds' notes, 2): a watch's open or
  close reply, a batch's reply, one row that costs a whole page, the
  client's small store at launch. Their likeliest cause, a client bound
  below what the engine sends, is client-bounds 3's, and client-bounds 4
  sets the pattern of a refusal kept to its own watch. Judged again once
  those goals land.
- **A stored turn that doesn't read:** an activity page already ends at
  it with an unread line, and a resume starts afresh past it.
- **An agent's live process channel:** one run, its agent pinned to its
  worker's build.
- **Cut writes:** the store's checked frames and the channel's framing
  already keep them whole or refused.
- **Setting a row aside, to let a start past it.** It is a repair of the
  store, not a command: removing a row moves the store's commit number
  past the deployment's header (`jig/crates/jig-protocol-store/src/open.rs`),
  some rows live in a task's log rather than the map
  (`jig/docs/design/protocol/store/logs.md`), and a kept copy beside the
  store needs its own rules for a crash midway. The ways out stay a limit
  that reads the row, the previous build, or a checkpoint; a repair, if
  one is ever needed, is the family's that owns the row.

## 7. Open questions

- **The client's words for *unreadable*.** Whether a person's read
  carries it as an existing answer or a new one is the goal's, within
  the client's layouts (`skein/docs/design/data/codec/layouts.md`).
