# A change written from a batch of ways

Provisional, 2026-12-01, from `../../../draft/ways-temper-dir.md`,
sections 6 and 7 (`../../../draft/ways.execution.md`, W10, its backend
part). A person explores ways on a page without writing anything, and
the page holds their edits as a batch, drawn by the read `WaysBatch`
(`../temper-dir.md`, 4.1). When they are ready, one request sends the
batch. Code writes the files, not an agent. The ways the project offers
**before** the edit decide whether Save starts a handed change or only
publishes a branch (`../../../draft/ways-only.md`, 4.5).

## 1. In one page

- **One request,** `WriteWays` on the client's wire (2), carrying the
  batch the read draws, whole.
- **Judged first, opening nothing on a fault** (2): the batch is laid
  over the home's last good tree and judged as the read judges it
  (`../temper-dir.md`, 4.1); a fault, a batch that changes no file, or
  one past what a change carries is refused with nothing made.
- **What it writes** (3): `ways.toml`, the ways' files and their
  charters' files, the stock's text where the batch takes a stock way;
  every other file of the repository, `.temper/`'s included, as the
  landing branch holds it.
- **The first offered landing exit** (4) starts its handed change,
  the files its input and the write job its producer (5). The change
  keeps the way's recipes; its gates, temper's check and the owners'
  sign-off hold as for any change (6). The page offers Review the change.
- **With none,** the write job only publishes a new `ways-N` branch in
  the home repository, outside the managed prefix, then stops. No change,
  merge or PR. The answer names the pushed branch and the page tells the
  person how to land it (4).
- **Read back** (7): the `ways` watch names the project's live written
  change, so a page offers "Review the change" on any device; Keep these
  with no edits, writing nothing, is kept as a person's fact (7).

## 2. The request

`WriteWays`, of the project its batch names, from any party with a role
there; whether the role may make the change is the core's to judge, as
for a work start (`opened.md`, 3). Its record and bounds are
`../../../client/forge/records-requests.md`'s: the batch is the read's
record whole, `WaysBatchRead`, so that what the page drew is what it
sends.

The root decides it in this order, each refusal answered with nothing
made:

1. **The batch's tree:** laid over the home's last good revision and
   judged by `../temper-dir.md`, 4.1, the stock's files added as that
   section says. A whole-batch refusal there (no home, the home's tree
   unread) or any fault, a way's or the batch's, refuses it,
   `ways_refused`, with the faults as the read gives them: each offered
   way's in `offer` order, then the batch's, at most 16, with the count
   past them.
2. **Something to write:** where every file of the composed tree is the
   last good tree's, byte for byte, it is refused, `ways_refused`, its
   one fault ``.temper/: the batch changes no file``. A page that keeps
   the ways as they are sends nothing.
3. **Room:** the files to write (3), as the write job's request holds
   them (4.1), past the write kind's spec bound less the job spec's
   other bytes, or the change's member, parameter 24's text counted, past
   jig's bound on a task's spec, refuses it,
   `ways_refused`, its one fault ``.temper/: the files to write hold N
   bytes, past the M one change carries``, N and M in bytes.
4. **The write:** select its way, if any, from the effective catalogue
   (4). A failed resolution or admission of a selected way is a refusal,
   never permission to publish the branch instead. Check the person's
   authority to write in that repository before dispatch in either case.

Its outcomes: `opened`, the task of the selected way once admitted;
`ways_pushed`, the branch and commit, **only after** a standalone write
is confirmed; `ways_refused`; `core_refused`; or unknown, no longer
held. Key and answer retention are the forge's (`../adoption.md`, 13).
A batch refusal without an effect is memory-only: after restart the key
answers unknown. A pending standalone write and its completed receipt
are durable. Retrying under the same key resumes or reports that write,
never a second publication. A second admitted change and the first meet
at landing as any two changes of the same files do.

## 3. What it writes

- **The composed tree's changed files:** each path of the tree the
  judgement judged (`../temper-dir.md`, 4.1) whose bytes differ from the
  last good tree's, or which that tree lacks, in byte order of path:
  `.temper/ways.toml`, a way's file under `.temper/ways/`, a charter's
  under `.temper/charters/`. Nothing else, and nothing is deleted: a way
  the batch's `offer` drops keeps its file, judged as a way's file
  `offer` doesn't name.
- **Over the landing branch's tip:** the write job lays those files over
  the tree of the tip it runs at (5), so every other file is the tip's:
  `ci.toml`, the hooks, `areas.toml` and every file outside `.temper/`.
  A tip whose `.temper/` moved since the last good revision keeps its
  other files; a file the batch writes is the batch's, and the change's
  diff shows what it replaces.
- **The stock's text:** where the batch takes a stock way, the way's file
  and its charters' files are the stock's, as `../temper-dir.md`, 4.1
  composes them, so the files written are those the judgement passed.

## 4. The way, or the branch alone

- **Select from the home's current good ways**, stock where there is no
  `ways.toml`, not from the edited tree awaiting judgement and landing.
  The first name in `offer` that is a landing exit, its start a handed
  change taking `diff` alone, governs the Save, never a delegate exit
  taking `diff` (`../../../protocol/way-file.md`, 4.4).
  Resolve its handed change as at a work start (`opened.md`, 3), retain
  its recipes, gates and `into`, the person its requester and funder in
  the home repository. Budget as allowed. The work's usual parameters
  carry the repository, base, title and way policy; parameter 24 (4.1)
  supplies the files instead of a source branch or copy link. Its
  authority delegates to the write job of 5; a role without that
  authority is refused. No producer agent.
- **No such way:** a keyed forge operation owns the write job, not a
  change of no way. Serialize allocation per repository. List its refs
  beginning `ways-`; read the **numeric maximum** of names consisting of
  that prefix and a nonnegative decimal integer, not their lexical order
  or the first hole. Name the new branch `ways-N`, N one past the highest
  (1 with none). Never allocate from a partial list or an overflow. The
  branch must be outside the repository's managed prefix.
- **Publish exactly once:** keep the repository, pinned landing tip, files,
  allocated name and keyed intent before dispatch. The standalone write
  job (kind 8, `../../worker/jobs.md`, 1) overlays the same files at that
  tip. It creates the **final** ref at the proposed commit, absent lease,
  with authority for that one target. Even an unchanged tree publishes
  the branch, at the tip. It never advances an existing ref. Record the
  attempt, target and proposed commit before publication. On a definite
  collision, allocate again from a fresh complete listing; after a lost
  answer, reconcile the recorded write, never allocate again merely
  because the ref now exists. If its result is uncertain, hold. Record
  the terminal receipt before answering. No hold, later write or deletion
  of this branch: it belongs to the person.
- **Show the outcome,** not a prediction: ``Pushed to ways-3. acme offers
  no way that lands code you hand in: land it with temper ctl work start
  --from ways-3 --way NAME once one is offered, or on your forge``
  (`../../../draft/ways-only.md`, 4.5). A merge on the forge does not get
  temper's pre-landing check or owners' sign-off. The subsequent read
  still judges `.temper/` and a fault keeps the last good revision
  (`../temper-dir.md`, 3).
- **Its title:** "Add .temper/ with your ways" where the home's last
  good revision holds no `.temper/ways.toml`
  (`../../../draft/ways-temper-dir.md`, 7), otherwise "Change how work
  runs".
- **Its words,** its pull request's body: ``Written by temper from the
  ways person N picked, over the last good .temper/ at COMMIT.``, N the
  person's number and COMMIT the last good revision's commit in
  hexadecimal; then a blank line and each file written, one a line,
  ``- PATH``, followed by `` (the stock's text)`` where the stock's text
  wrote it whole.

### 4.1 Parameter 24, the files to write

Bytes: the write job's request in base64, the standard alphabet,
padded. The request is the worker wire's `WriteRequest` encoded as a
versioned record, so that a later layout reads it by its fingerprint:
`message`, the change's title, and `files`, at most 64, each a
`WriteFile` with its `path` and `text`, in path order (3). It is base64
because jig holds a task's bytes parameters as UTF-8 text (its
`valid_spec`, at admission), and a versioned record's bytes are not;
decoded, it is the job's request exactly. One pair of functions beside
the request's codec makes and reads it, for the root and the start
alike. The change's producer is the write job with the decoded request;
the start reads nothing else from it. A value that doesn't decode, from
base64 or as the request, a file outside
`.temper/ways.toml`, `.temper/ways/` or `.temper/charters/`, no file at
all, parameter 24 beside parameter 3, 16, 17, 18, 19 or 22, or number
parameter 11 of 1, refuses the change's start as a malformed parameter.
Its start is refused, naming the kind, where its authority does not
delegate to kind 7.

## 5. Produced by the write job

- **As a close step's change is** (`README.md`, 1): the change makes its
  own branch, `temper/<root>/c<task>` (`../branches.md`), at its
  landing branch's tip, the job's checkout, and its producer is the
  write job, kind 7, with parameter 24 as its request
  (`../../worker/jobs.md`, 2). No agent runs, and no producer's charter
  is named.
- **Its head:** the job commits the files over the tip, the commit's one
  parent that tip, and pushes it as a fast-forward onto the change's
  branch; the change learns its head from its branch, read afresh, and
  opens its pull request as any change whose producer pushed.
- **Nothing pushed:** a job whose files leave the tip's tree unchanged
  pushes nothing, and the change ends with no change, as a catch-up
  already contained does (`../branches-closer.md`, 1).
- **No stored form moves:** the producer is the change's producing
  delegate and its state a produced change's, both as stored today; the
  files live in the change's parameter and the job's spec alone.
- **Trouble:** a job that fails or is refused is a producer's failure,
  held for the person as a close step's job is; a branch moved by
  another writer is drift (`drift.md`, 1). Until a worker of a build
  that declares kind 7 is connected, the job waits for one, saying why,
  as any kind no worker declares.

## 6. Then as any change

- **Its way, its gates and its trouble** are `README.md`, 2's and
  `opened.md`, 5's: the project's rules decide what it needs, unchanged,
  and an agent's review a rule asks for runs as for any change.
- **temper's check of the tree that lands:** the change touches the
  method, so it is always covered (`../temper-dir.md`, 4): it waits for
  the judgement of the tree that will land, whatever the rules say.
- **The owners' sign-off,** on by default (`../temper-dir.md`, 5): where
  it is in force the change also waits for one owner's approval, on the
  forge or in temper's ask (`../temper-dir.md`, 5.1). On a first project
  the person who sent the batch is its owner, so the ask reaches them,
  and reading the diff and approving the ask is one step.
- **Landed,** the read of the home's `.temper/` that follows the landing
  makes it the project's revision (`../temper-dir.md`, 3), and the
  `ways` watch redraws.

## 7. Read back

- **The Save reply** belongs to the keyed batch the page submitted.
  Show Review the change for `opened` and the words of 4 for
  `ways_pushed`. A pending job is not a pushed branch. Neither the
  newest `writing` task nor a branch name predicted by the client
  answers a particular Save.
- **The project's written change** is a live change task of the project
  with parameter 24, the newest by task number where there are several;
  the root finds it among the core's live tasks, storing nothing. The
  `ways` watch's document names it, `writing`, its task and title, and
  says whether the home's last good revision holds `ways.toml`,
  `own_ways` (`../../../client/forge/records.md`, 13). The watch is
  marked as a written change is made and as it ends, beside its other
  marks.
- **Keep these with no edits,** the act that keeps the project's ways as
  they are and writes nothing, sends `Dismiss { ways(project) }`: a
  person's fact, `Ways { project }`, kept by the engine beside the skip,
  so that it holds on every device and across reloads and restarts
  (`../attention.md`, 1; `../../../client/forge/records.md`, 8). It opens
  no change and is never undone; the page that offers it is W14's.
- **To begin's ways step** reads them and the person's dismissals
  (`../../../client/pages/home-to-begin.md`, 1, *Its ways step*).

## 8. Upgrades

- **A standalone write** keeps its intent and keyed receipt and is run
  only by a worker declaring kind 8; a worker knowing kind 7 alone can
  still produce a written change, never this create-only publication.

- **The written change stores nothing new:** the change's parameters are jig's task
  parameters, its delegate and its states are stored as today, and the
  files written are in formats main already reads.
- **One stored layout moves:** the store's `PersonFact` gains `ways`,
  appended, so a `Dismissed` row moves by its fingerprint and an older
  row is converted as it is read by the plan derived from the two texts,
  with no by-hand step on dev.fabrig.ai (the goal's requester, 2026-12-02:
  a step done on one device stays done on every device and after a reload,
  as the skip's is; `../../../protocol/store.md`, sections 2, `Dismissed`,
  and 3).
- **The client's wire** gains the request and its refusal, and the
  `ways` document two fields with their defaults, the layout moving by
  its fingerprint, no version moving (`../../../protocol/wires.md`,
  section 9).
- **The worker's wire** gains the write job's request records, and the
  worker declares kind 7 once built; the engine places it on no worker
  of an older build (`../../worker/jobs.md`, 1), so a written change
  waits for a worker of the new build.

## 9. Testing

Focused and fuzzy suites alone:

- **The worker's world** (`temper/tests/worker/domain`): the write job
  delivering a commit with nested files added and replaced, nothing for
  files the tip already holds, a moved branch refused, and invalid
  requests.
- **The engine's world** (`temper/tests/engine/domain`): the read and
  the request composing the same tree, the stock's text where a batch
  takes a stock way; a batch written as one change holding only its
  files, `ci.toml`, the hooks and `areas.toml` kept; both titles; a
  batch refused by the judgement, one that changes no file and one too
  large, each opening nothing; the change landing under temper's check
  and the owner's sign-off answered in temper; the `ways` document's
  `writing` and `own_ways`.
- **The client's domain:** To begin's ways step counted done in each case
  `../../../client/pages/home-to-begin.md`, 1 names, Keep these's fact among
  them, and read again the same from a fresh session's dismissals.
- **The person's fact:** `Dismiss { ways(project) }` saved, answered,
  marked and restored at restart beside the skip in the engine's forge
  domain; its store key and record round trip; a `Dismissed` row written
  at dev.fabrig.ai's layout read at the new one unchanged.

## 10. Open questions

- **Rebased on a moved tip:** a base that moves while the change waits
  is taken as any change's; laying the batch again over the new tree,
  as `../../../draft/any-project.md`, 7.3 asks of "Set up temper here",
  comes with that change.
- **One at a time:** whether a second write while one of the project's
  written changes lives should be refused, naming the first.
- **From the terminal:** `temper ctl` taking the same pick
  (`../../../draft/ways.execution.md`, W10).
