# When a project's `.temper/` isn't read

Provisional, 2026-12-07, from `../../draft/project-as-code.md`, section
6 (its part 5). What a project runs by when no revision of its home's
`.temper/` reads under this build, and how its owners are told. The
record a read keeps, and the read itself, are `temper-dir.md`, 2 and 3;
this document says what the project's readers take of that record.

## 1. In one page

- **The `.temper/` in force** (2): the last good revision where it
  reads under this build; the stock where none does and a judgement says
  why; unread before any read has said either.
- **The stock** (3): the project runs as if its home held no
  `.temper/`. Every reader takes what it takes for such a home, but
  for the charters jig already holds, which stay.
- **Told once** (4): one line naming the file, its commit and the fault,
  on How work runs, in `temper ctl settings show` and on a Needs you
  card for the project's owners, until a revision reads.
- **The fix is a landing** (5), judged as any; no landing is held while
  the stock runs.
- **A repository's own `ci.toml`** (6) that a start can't take runs as a
  repository without one, and its row says so.

## 2. The `.temper/` in force

- **One of three, per project,** kept in the forge's memory beside the
  record, never stored:
  - *the revision:* the record's last good revision (`temper-dir.md`,
    3), where it reads under this build: a good read took it since this
    start, or this start judged it with no fault (below);
  - *the stock:* where no revision reads and a judgement says why: this
    start judged the last good revision with a fault, or the project has
    no good revision and a read since this start judged its tree with a
    fault, none good yet. It keeps its cause: the commit judged, the
    fault's words as the record's refusal writes them, the first fault
    ``PATH:LINE: WHY`` with the count past it (`temper-dir.md`, 3), and
    since when this engine has run the stock;
  - *unread:* no good revision and no judgement saying why: before a
    read answers, while the forge fails each, and from a change of home
    until the new home's read. A start naming a way or taking a default
    one waits, saying why (`../ways/README.md`, 2). A read the forge
    failed is no verdict on the tree, so the stock never runs for one
    (`../../draft/ways-temper-dir.md`, 5, *Stock only on a verified
    absence*).
- **Judged at each start:** as the forge restores, once the root has
  given it the deployment's charters and before it answers any start,
  each project's last good revision is judged as a settings change
  judges one (`../../protocol/temper-dir.md`, 8.1): its `files`, each a
  regular file, no `hooks/`, laid on itself, its home the project's,
  against the deployment's charters and the judgement's bounds as this
  start has them. With no fault, the revision is in force. With one,
  the stock runs, its cause the revision's commit and that judgement's
  fault, since this start. The judgement writes nothing: the record's
  `number`, `files` and `refused` stay what reads made them. The read
  every start makes (`temper-dir.md`, 2) then judges the landing
  branch's tip, as any read does.
- **A jig limit below a held set:** jig restores its sets before the
  forge, and a limit lowered under one it holds (`tasks.charters`,
  `tasks.charter_parts`, `core.run_bytes`) refuses the start, saying
  which, as any data jig holds past a lowered limit does
  (jig's `jig/docs/design/protocol/limits.md`, *Settings' limits*); the operator raises it back. The stock covers every other
  fault: a bound or a format of temper's, a deployment's charter the
  tree names, a jig limit under a set jig doesn't hold.
- **Moved by a read,** in the decision that takes its last answer:
  - a good read puts its revision in force, whether or not its `number`
    moved, and ends the stock;
  - a read judged with a fault keeps a revision in force where one is,
    the last good holding (`temper-dir.md`, 3); else the stock runs, its
    cause the read's commit and words, its since kept where it already
    ran;
  - a read the forge failed, or an answer dropped for its observation or
    its home, changes nothing.
- **A change of home,** or the home released, ends the stock and the
  revision in force: unread, or a project with no home, which reads
  nothing and takes the stock ways as today (`../ways/README.md`, 2).
- **Not judged again between:** a settings change that would make a
  revision in force fault is refused (`../../protocol/temper-dir.md`,
  8.1), so only a start or a read moves what is in force. A project
  running the stock blocks no settings change, its revision judging
  with a fault already.
- **The last good revision first:** it is the project's own and was
  checked; the stock only where none reads, which always reads
  (`../../draft/project-as-code.notes.md`, N5).

## 3. What the stock gives

Every reader of a project's home `.temper/` takes the `.temper/` in
force; under the stock, what it takes for a home whose tree holds no
`.temper/`, as `temper-dir.md`, 3 gives one with `method` false:

- **The ways:** the stock ways, their default and the stock's chat
  recipe (`../ways/README.md`, 2; `../../protocol/way-file.md`, 8). A
  start naming a way the stock lacks is refused as for any way not
  offered.
- **The classes:** the stock's, what reaches a person and its sets
  (`attention.md`, 6).
- **The areas:** kind 14's, as with no `.temper/areas.toml`
  (`../areas.md`, 2).
- **The charters:** the set jig's core holds stays, the last good
  revision's, checked when given; the root gives the core no set while
  the stock runs (`../agent/project-charters.md`, 4). jig takes a set
  only at a revision above its newest, and a way's tasks bind the set
  at the revision's `number`, so an empty set and the revision's again
  at the same `number` can't both be given; the held words read, and
  the draft names no charters among what the stock gives.
- **Rules by path and path sets:** the stock ways', recorded at each
  change's start (`../ways/README.md`, 3 and 9).
- **The delivery hook's hint:** none (`temper-dir.md`, 3).
- **The landing:** the project's landing rules, how it lands and the
  owners' sign-off, as for a home holding no `.temper/`
  (`../landing-settings.md`, 1.1; `temper-dir.md`, 5).
- **Running work keeps its way** (`../ways/README.md`, 9): work started
  under the stock keeps the stock's way once a revision reads, and work
  started before keeps the revision's.
- **What reads a tree at its commit is unchanged:** the check before
  landing and the sign-off's walk (`temper-dir.md`, 4 and 5), a way
  batch laid over the last good tree (`temper-dir.md`, 4.1), so that its
  faults show what a change must mend, and the hooks, run from a job's
  checkout.

## 4. Told to the owners

- **The line:**

  ```
  NAME's .temper/ at C12 isn't read: FAULT; NAME runs by temper's stock until a landing fixes it.
  ```

  NAME the project's name, C12 the cause's commit at its first twelve
  hexadecimal digits, FAULT the cause's words.
- **Where the owners look:**
  - How work runs, under its ways' head
    (`../../client/pages/settings-workflow.md`, 1);
  - `temper ctl settings show project-landing`, `project-gates` and
    `project-areas`, before the value (`../../client/ctl/tools-reads.md`,
    1);
  - Needs you, a card for each person holding the project's owner role,
    role 0 (`../../client/pages/needs-you.md`, 1, *The open cards*).
- **Once, until a revision reads:** the root derives one row per
  project from the `.temper/` in force whenever it makes a document; a
  new cause changes the row in place, and it goes once a revision is in
  force or the project has no home. It is no person task: nothing
  answers it, it is never offered on, and a start makes none afresh.
- **On the clients' wire:** `WaysPanel.stock` and `SettingAnswer.stock`,
  and the `approvals` document's `stock` rows
  (`../../client/forge/records-stock.md`, 1). Each decision that
  moves what is in force, or its cause, sends the project's `ways` and
  the `approvals` subject again.

## 5. The fix

- **A landing,** of a change touching `.temper/`, judged by the check
  before landing as any (`temper-dir.md`, 4): its tree must judge with no
  fault under this build. It waits for an owner's sign-off where the
  sign-off is in force (`temper-dir.md`, 5), as the landing in force
  gives it, the stock's on.
- **No landing is held for it** (the user, 2026-12-07): the stock may be
  looser than the project's own rules, a rule by path dropped meanwhile,
  and being told is enough. A change whose tree keeps the base's fault
  is held for a person as an inherited fault is (`temper-dir.md`, 4),
  as before.
- **How such a tree gets there:** a `.temper/` that doesn't read
  reaches the landing branch only from outside temper, by an upgrade, or
  by a bound lowered at a start, never through temper's check.

## 6. A repository's own `ci.toml`

- **Runs as a repository without one:** a stored file a start can't take
  (`../landing-settings.md`, 1.4) leaves the repository on kind 5's
  entry for that start, as a repository holding no `ci.toml` is, the
  stock's being none (`../../draft/project-as-code.md`, 4.2).
- **Said on its row:** the start keeps, in memory beside where the
  repository's gates and tiers came from, the commit and fault of the
  file it didn't take. The repository's `RepositoryFile` carries them as
  `not_taken` (`../../client/forge/records-stock.md`, 1); How work runs and
  `settings show project-gates` and `project-landing` say ``C12 isn't
  taken at this start: FAULT``, beside the once-said line on stderr.
  Needs you shows none: the home's `.temper/` is the project's, a
  repository's file its gates alone.

## 7. Upgrades

- **Nothing stored moves:** what is in force, the stock's cause and a
  file not taken are memory alone, made again at each start.
- **The clients' wire** gains `Approvals.stock`, `WaysPanel.stock`,
  `SettingAnswer.stock` and `RepositoryFile.not_taken`, each added last
  with its default, empty or none; no version moves (`AGENTS.md`, 2). A
  client of the build before draws none of them.
- **What a start changes:** a project whose last good revision reads
  under this build runs as before. One with no good revision whose read
  faulted, which waited before, runs the stock from this build's first
  start. One whose revision a bound lowered since refuses runs the stock
  where it ran its revision's ways before, and its owners are told; a
  jig limit lowered under a set jig holds refuses the start (2).

## 8. Testing

The forge domain's focused tests over the fake forge, and a story in the
domain world crossing the root.

- **What is in force:** at a start, a stored revision judging with no
  fault in force, and one a lowered bound refuses the stock, its cause
  that judgement's, its record unwritten; a read judged with a fault
  with no good revision the stock, one the forge failed unread; a good
  read ending the stock, its `number` moved or not; a read judged with a
  fault while a revision is in force keeping it; one while the stock
  runs changing its cause and keeping its since; a change of home
  unread.
- **The readers under the stock:** the stock ways offered and started,
  a start naming the project's own way refused as not offered; the
  stock classes; kind 14's areas; no set given to the core while the
  stock runs, the one it holds kept.
- **Told:** the `approvals` document holds one `stock` row for an
  owner and none for a maintainer; a second faulting read keeps one
  row; a good read removes it; `WaysPanel.stock` and
  `SettingAnswer.stock` filled; a repository's `not_taken`.
- **The story** (`../../draft/project-as-code.md`, 10, part 5): a home
  whose last good revision a lowered bound refuses at a start runs the
  stock's ways and rule, its owner sees one card, and a landing that
  fixes `.temper/` waits for an owner's sign-off, lands once given, and
  puts the revision back in force, the card gone.
- **The clients:** How work runs' line and a repository's not-taken
  line; the card on the web and in the terminal's launchpad; `settings
  show`'s lines and their JSON.

## 9. Later

- **A raise taken at once:** a settings change raising a bound the
  stock runs under could judge the last good revision again and put it
  back in force at that decision, rather than at the next read or start.
- **The last good revision over a refused read** is still unseen by the
  pages (`temper-dir.md`, 8, *Seen by a person*): this document says
  only where the stock runs.
