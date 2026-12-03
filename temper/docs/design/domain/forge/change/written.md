# A change written from a batch of ways

Provisional, 2026-12-01, from `../../../draft/ways-temper-dir.md`,
sections 6 and 7 (`../../../draft/ways.execution.md`, W10, its backend
part). A person explores ways on a page without writing anything, and
the page holds their edits as a batch, drawn by the read `WaysBatch`
(`../temper-dir.md`, 4.1). When they are ready, one request sends the
batch, and code, not an agent, writes one branch from it and opens it as
the person's own change, which lands by the project's rules after
temper's check and, where it is in force, an owner's sign-off. The page
that sends it and draws the change ("Review the change") is W14's.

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
- **The person's own change** (4): built as a change a person opens from
  a pushed branch is (`opened.md`, 3), its source the files to write,
  bytes parameter 24 (4.1), titled "Add .temper/ with your ways" on a
  project with no `ways.toml` yet and "Change how work runs" on one with
  its own ways.
- **Produced by code** (5): its producer is the write job, kind 7
  (`../../worker/jobs.md`), run at a branch made at its landing branch's
  tip, as a goal's close step's is; no agent writes it.
- **Then as any change** (6): its way, its gates, temper's check of the
  tree that lands and the owners' sign-off, on by default, so on a first
  project the person, its owner, reads the diff and signs it in temper
  in one step.
- **Read back** (7): the `ways` watch names the project's live written
  change, so a page offers "Review the change" on any device; Keep these
  with no edits, writing nothing, is kept as a person's fact (7).

## 2. The request

`WriteWays`, of the project its batch names, from any party with a role
there; whether the role may make the change is the core's to judge, as
for `OpenChange` (`opened.md`, 2). Its record and bounds are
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
4. **The change:** built and sent to the core (4); the core's refusals
   and the builder's are `core_refused`, as `OpenChange`'s are
   (`opened.md`, 3).

Its outcomes: `opened`, the change's task, once the core has made it;
`ways_refused`; `core_refused`; or unknown, no longer held. It is keyed,
kept and answered again under its key as `OpenChange` is (`opened.md`,
2; `../adoption.md`, 13), with one difference: the forge's stored table
of kept answers has no case for `ways_refused`, and the goal that built
this request changed no stored form, so a `ways_refused` is kept while
the engine runs and not stored. After a restart its key answers
unknown, as an answer no longer held does; it made nothing, so the page
sends the batch again under a new key. `opened` and `core_refused` are
stored as `OpenChange`'s are. A second write while one of the project's
written changes lives is not refused: it makes a second change, and the
two meet at landing as any two changes of the same files do.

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

## 4. The change it makes

- **The person's own change,** by the builder and the origin of
  `opened.md`, 3: the person's creating offer in the project, its
  authority narrowed as a run's change is, admitted as the person's
  batch, the person its requester and its funder, no goal above it and
  its question route `none`. Its delegation holds the write job, kind 7,
  beside what `opened.md`, 3 gives an opened change; a role whose
  delegation lacks kind 7 is refused by the core as the executor
  lacking.
- **Its repository and landing branch:** the project's home repository
  and its landing branch (`../adoption.md`, 12).
- **Its budget:** as allowed, as `OpenChange`'s `as_allowed`
  (`opened.md`, 3): its reviews, resolutions and repairs spend it; the
  write job spends nothing.
- **Its parameters:** 1, the repository; 2, the landing branch; 10, the
  title; 24, the files to write (4.1). No 3, 4, 11, 16, 17, 18, 19 or 22:
  no handed branch, no body of its own, no producer's charter, no pushed
  source.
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
