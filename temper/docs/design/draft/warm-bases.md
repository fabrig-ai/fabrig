# Warm workspaces from a base

Draft, 2026-12-15, from ops' work that day on a dev.fabrig.ai worker, with the user's choices, revised with the user on 2026-12-16. A new workspace starts from an empty directory today (`../domain/worker/checkouts.md`, section 1), so a run's first build compiles the whole repository, and for fabrig that is most of a run's wait before its first edit is checked. Ops kept a reference checkout warm at main outside temper and copied it by reflink into each CI job, and the gate went from compiling to finding everything fresh. This draft takes that into the worker: a warm base per repository, kept at its landing branch's head by the worker, which each new workspace copies.

It answers `../domain/worker/checkouts.md`, section 30's *A workspace kept past its workstream* another way: a workspace stays its workstream's, and what crosses workstreams is the base, which no confined run can write; so `TEMPER_INTERNAL_WORKSPACE_REUSE` goes for good. It adds a moment, `warm`, to `../protocol/hooks.md`, 2.1, and departs for that hook alone from *A hook uses only what its checkout holds* (`../protocol/hooks.md`, section 3; `../protocol/tooling.md`, section 2). Its reasons, what was measured and the alternatives weighed are in `warm-bases.notes.md`.

## 1. In one page

- **A base per repository** (section 3): a work tree at its landing branch's head, with what the project's build left in it, and its git directory with its index and its files' contents, under `bases/` in the worker's root beside `stores/`. Kept by the worker, granted to no confined run.
- **The project turns it on, and says how to warm it** (section 4): `.temper/hooks/warm`, run in the base after each update, from the landing branch's version. The hook is the only switch: no setting of the worker's or the deployment's turns bases on or off. fabrig's runs the gate's build commands. No hook, no base: today's behaviour.
- **Refreshed after each landing** (section 5), one update at a time per base: the engine tells each worker of each move of the landing branch, by a job, and the worker copies the base, checks the new head out in the copy, runs the hook there, checks the tree is still the head's and puts the copy in place whole, so no workspace ever copies a half-updated base.
- **A workspace is a copy of the base** (section 6): a reflink copy of its work tree, index and contents, then a check out of the run's start, which rewrites only the files that differ, so a build recompiles only the crates they reach. The workspace's layout, its two git directories and its reach stay as they are. A root that can't clone files makes workspaces as today.
- **A fresh copy per hold** (section 7): with copies this cheap, each hold of a repository with a base copies it afresh, and `TEMPER_INTERNAL_WORKSPACE_REUSE` goes for good, with the change that brings the copies.
- **CI copies the worker's base later** (section 10), in place of its own reference checkout (the user's choice).

## 2. What it's built from

On a dev.fabrig.ai worker, outside temper, as of 2026-12-15 (figures and detail: `warm-bases.notes.md`, section 1):

- **A reference checkout of main:** shallow git, a work tree and `target/`, about 56 GB logical, built with the gate's build commands (`cargo nextest run --workspace --no-run`, `cargo clippy --workspace --all-targets` and the wasm32 clippy), on XFS with reflink. Its git sets `core.checkStat=minimal` and `core.trustctime=false`, so `git status` after a copy takes about 150 ms, where re-hashing every file took 7 s.
- **Updated each minute that main moved:** a reflink copy of the reference, main checked out in it, `cargo fetch --locked`, the gate's builds (15 to 36 s, a shared compile cache serving most), then the copy and the reference swapped by an exchange of names under an exclusive lock, and the old one deleted.
- **The gate copies it** into a job directory under a shared lock (4 to 6 s for 56 GB, almost no physical space), fetches and checks out the candidate, runs its steps and deletes the copy. A landing's gate took 1 min 23 s with nothing compiled: clippy 2 s, the focused tests 9 s on 16 of 496 packages.
- **Why it works:** cargo judges a source fresh by its mtime; a reflink copy keeps mtimes, and a check out rewrites only the files that changed, so only their crates rebuild. cargo's fingerprints don't depend on the checkout's path, once the tests that compiled their path in stopped doing so (cf7b7aadc1). A change an implementer already built is served by the compile cache. A leaf change in a copy rebuilt in 10 s once temper-version's debug builds stopped reading git (0aa7bc8821); it took 26 s before.

## 3. The base

### 3.1 One per repository

- **Its key is the repository's remote,** as a store's is (`../domain/worker/checkouts.md`, section 2), and it follows one branch, its landing branch, main for fabrig, as the engine tells the worker of it (5.1). Every start of the repository finds it by its remote, whatever its item names: a landing branch, a pin, a goal's branch (`../domain/worker/hosted-runs.md`, 1.1; section 8).
- **Which repositories have one:** those whose landing branch's head holds a `warm` hook (section 4), on every worker whose root clones files (6.3). The hook is the switch (the user, 2026-12-16): a project turns bases on by landing it and off by removing it, and its owners see it land as any change to `.temper/hooks/` (`../protocol/hooks.md`, section 3). Any other repository has none, and its workspaces are made as today. A head without the hook retires the base: it goes to `trash`.
- **Its first warm** is an update from nothing (5.2). Until one ends whole, workspaces are made as today.

### 3.2 Where it sits

```
the worker's root
├── stores/<token>/          as today (../protocol/git.md, section 2)
├── bases/<token>/           a base, named by its store's token, kept across starts
│   ├── tree/                the work tree at its head, with what the hook left, and a .git as a run's (3.3)
│   ├── git/                 its worker's git directory, bare, borrowing the store
│   ├── home/                the hook's HOME and TMPDIR, private
│   └── head                 the head it was warmed at, and when, written last
├── warming/<token>/         a base being updated, put in place of bases/<token> once whole
└── …                        workspaces, gitdirs, making, trash and the rest, as today
```

- **Its token is its store's,** so a restart finds each base beside the store it borrows.
- **It borrows its store** as a workspace does, through relative alternates (`../protocol/git-operations.md`, 1.2), at the same depth in `bases` and `warming`, so a move keeps them reading. Its fetches use references of its own in the store, `refs/temper/bases/<token>`, which no workspace's `Make` removes (`../protocol/git-operations.md`, 1.1).
- **Its store's lifetime holds it:** a store with a base is never set aside for another remote's slot (`../domain/worker/checkouts.md`, section 2), so the cache keeps at most one base per store; a store set aside otherwise takes its base to `trash` with it.
- **Kept across starts,** as a store is (`../protocol/git.md`, section 2): a cache whose loss costs one warm. `warming` is set aside at each start, as `making` is, and so is a base whose `head` is missing, doesn't read, or names a commit its git directory's HEAD isn't at.
- **Kept packed:** its git directory has its own count, as a workspace's repository has (`../domain/worker/checkouts.md`, section 4), its fetches and contents counted, and it is packed where due at each update (5.2).

### 3.3 Who writes it

- **The worker and the hook:** the worker's git operations name its git directory and tree as they name a workspace's (`../protocol/git.md`, section 3), and the `.git` in its tree is a view written as a run's is (`../protocol/git-operations.md`, 1.13), so the hook's git sees the head, clean, as a run's would. The hook is the project's landed code, run in the worker's account as a merge or a close job's hook is (4.2), so what it leaves in the base reaches every workspace copied from it, as main's code does.
- **No confined run is granted it:** a confined run's reach grants its own workspace and borrowed objects alone, never the worker's root (`../domain/worker/reach.md`, section 2). A workspace copied from it is an ordinary workspace, granted as any.
- **An unconfined run or job could write it,** as it can write anything of the worker account's: the stores, the worker's git directories (`../domain/worker/checkouts.md`, section 3) and the worker's own files, since its processes have the account's access whole (`../domain/worker/reach.md`, opening). A base opens nothing to it that it doesn't hold already, though what it writes there, build outputs that every later run executes unchecked, reaches further than a store's objects. So nothing but the hook turns bases on (3.1): a deployment that runs work it doesn't trust unconfined has given that work the worker, base or none.

## 4. The warm hook

### 4.1 Its contract

- **`.temper/hooks/warm`,** a hook's file as `../protocol/hooks.md`, 2.2 has every hook's, found and checked as the worker finds a job's hook (`../protocol/hooks.md`, 4.3), in the base's new head: the landing branch's version, so a change to it reaches the base once it lands (`../protocol/hooks.md`, section 3). A file at the path that isn't a hook fails the update, as a fault of the hook's.
- **Run in the base being updated,** `warming/<token>/tree`, after its check out (5.2), its argument list the hook's path and `warm`. Exit 0 lets the update go on to its check (5.2, step 6). Any other exit, or its time running out, discards the update, and the base stays at its previous head.
- **What it builds is the project's:** what a run's first build would, so that each copy finds those outputs fresh. fabrig's runs `cargo fetch --locked` and the gate's build commands (section 2), the same ones, so a run in its copy and a gate in its own (section 10) find the same outputs fresh.
- **What it must leave:** the head's tracked files as the check out wrote them, which the update checks (5.2, step 6); outputs only where the repository ignores them, `target/` for fabrig, since a copy's check out keeps ignored files and removes untracked ones (6.1).
- **What it must not do:** make its outputs depend on the checkout's path or its git state, since every copy has another path and another git directory. fabrig's tests that compiled their path in (cf7b7aadc1) and temper-version's debug builds that read git (0aa7bc8821) were such: each made every copy rebuild most of the workspace. The hook's head says so, as `../protocol/hooks.md`, 2.1 has each hook's head say its contract.

### 4.2 How it runs

- **As a job's command runs** (`../protocol/tooling.md`, section 2): in the worker's account, its process group killed whole at its time and reaped before anything is put in place, with no credential and no token. Its output goes to the worker's log, bounded as a job's (`../domain/worker/output.md`).
- **Unconfined** (the user, 2026-12-15): no Landlock reach, as no job has one (`../domain/worker/reach.md`, section 1). It is landed code, the trust a merge or a close job's hook already has, run by each worker's warm job (5.1).
- **Its environment** is the agents' own, `application.environment` (`../protocol/configuration/worker.md`, section 1), which holds no forge credential, so that `PATH`, the toolchains and the caches it names (`CARGO_HOME` among them) are the ones a run builds with; `HOME` and `TMPDIR` are the base's private `home/`.
- **Its network** is the machine's, as a job's is, and unlike a job's command it may use it: it fetches what main's build needs from where the build names, third-party crates among them, which a confined run can't (section 9). It never reaches the forge: it holds no credential for it. This is the hook's departure from `../protocol/hooks.md`, section 3 and `../protocol/tooling.md`, section 2 (the user, 2026-12-15).
- **Its time:** a `[warm]` table's `timeout_seconds` in `.temper/hooks/config.toml`, read as `../protocol/hooks.md`, 2.3 reads the others' and cut at the same ceiling, `forge.hook_timeout_max_ms`; silent, the ceiling (13.6). An older reader faults an unknown table and fails every hook of the repository with it (`../protocol/hooks.md`, 2.3), so a repository names `[warm]` only once its workers and its engine read it.

## 5. Kept at the head

### 5.1 Told by the engine

The engine tells each worker of each move (the user, 2026-12-16): it already follows branches' tips, and only an assignment gives a worker the identity that a fetch and a check out's contents need (`../domain/worker/checkouts.md`, section 26: the worker holds no identity until one grants it).

- **A warm job,** a job kind of temper's beside trial's (`../domain/worker/jobs.md`), hosted as any job is (jig's `domain/hosts/hub.md`, section 9): its spec names the repository, its landing branch and the head to warm; its workspace's item names the repository's remote and its forge's identity, which the workspace keeps and the hook is never given; its result is the head warmed, or that the head holds no hook. Its prepare is 5.2's steps 1 to 4, in `warming/`, its run the hook, and steps 6 to 8 end it; it holds no workspace of the cache and delivers nothing. It takes a place as any job does, so admission and the disk budget count it.
- **Declared only where it can run:** a worker declares the warm kind in its hello only where its root clones files (6.3), so the engine sends none to a worker that couldn't keep a base.
- **The engine follows each repository's landing branch,** as it follows a tier's (`../domain/after-landing-runs.md`, section 2), whether or not a tier names it: at each move of its tip, by temper or by anyone, it sends each linked worker that declared the kind one warm job for that repository at the new head.
- **The job's checkout decides,** as a merge or a close job's does (`../protocol/hooks.md`, 4.2): a head with the hook is warmed (5.2); a head without it retires the worker's base, if it has one, and the job ends at once, its cost a fetch and one read of the head's tree (13.7).
- **One at a time per worker and repository,** the next at the newest tip, as a tier's runs are: a move while a warm job is out makes one more once it ends, at the newest head then, so one update covers every landing since the last.
- **A worker catches up:** its hello names each base it kept, by remote and head (3.2), and the engine sends a warm job to a worker whose base's head isn't its branch's newest, and to a newly linked worker for each repository whose last warm found the hook, so a new worker, or one that was away, warms without waiting for a landing.
- **A failed warm job** is tried again within its tries, as any job is (jig's `domain/hosts/hub.md`, section 9), then waits for the next move. The base stays where it was meanwhile.
- **New to jig: a job for a named worker.** The fleet places a job on any host that declared its kind (jig's `domain/engine/fleet.md`, section 2); a warm job is for one worker, its base's. jig gains that before temper uses it, as it owns placement.

### 5.2 How

1. **Copy** `bases/<token>` to `warming/<token>` by reflink (6.3), the base held for reading (6.2). With no base yet, make `warming/<token>`'s git directory and tree as `Make` and `Clone` make a workspace's repository (`../protocol/git-operations.md`, 1.1 and 1.2).
2. **Fetch** the new head into the store, under the base's references, and point the base's git at it, as a prepare's fetch does (`../protocol/git-operations.md`, 1.3).
3. **Check it out,** removing untracked files and keeping ignored ones, as a chat's copy's check out does (`../protocol/git-operations.md`, 1.16), with git's stat check reduced for this one check out (6.4): git writes only the files whose contents differ, fetching them into the base's git directory.
4. **Fetch the rest of its contents:** every file's of the head that neither the base's git directory nor its store holds, as `Contents` fetches a tree's (`../protocol/git-operations.md`, 1.15), so a copy finds every file's contents of the head in what it copies or in the store (6.3).
5. **Run the hook** (section 4).
6. **Check the tree:** refresh the base's index with git's own, unreduced check (`git update-index --refresh`), which re-reads every file the copy touched, then list the tracked files that differ from the head. Any is the hook's fault, and fails the update. So a base's index matches its tree by git's whole check, and its tracked files are exactly its head's.
7. **Pack** the base's git directory where it is due (3.2).
8. **Write `head`,** then **put it in place** (6.2): with no copy reading the base, move `bases/<token>` to `trash` and `warming/<token>` to `bases/<token>`; the first warm has only the second move. Each move into `trash` wakes the sweep, as a `Make`'s end does (`../protocol/git-sweep.md`, section 4).

- **The second move is the update's end.** Before it, the base is the old one; after it, the new one. A failure, a cancel or a stop before it moves `warming/<token>` to `trash` and leaves the base as it was. A crash between the two moves leaves no base, and the next update makes one from nothing.
- **Each step under its operation's deadline,** the forge's or the disk's (`../domain/worker/checkouts.md`, section 6), and the hook under its own (4.2).
- **Told in the worker's log:** each update's base, the heads it moved from and to, each step's time and how it ended. A failed hook leaves the base where it was, so later workspaces copy the older head and pay the difference. How a failure is told beyond the log is open (13.4).

## 6. A workspace from a base

### 6.1 Its prepare

A repository of a run's hold whose remote has a base, on a root that clones files, is copied from the base where `Make` and `Clone` make it from nothing today:

1. **Copy** `bases/<token>/tree` to `workspaces/<workspace>/<repository>` by reflink, keeping each file's mode and mtime, the base held for reading (6.2).
2. **Set its `.git` aside:** the copy's `.git` is the base's view, written by the worker but read by the hook's git, so it goes to `trash`, and the view makes the run's afresh (`../protocol/git-operations.md`, 1.13).
3. **Make its worker's git directory** as `Clone` does (`../protocol/git-operations.md`, 1.2), then copy into it by reflink, under the same hold, the base's `index`, the whole of its `objects/pack` (each pack with the files git keeps beside it, `.idx`, `.promisor` and the rest) and any loose object, and set its HEAD detached at the base's head, which the store holds. Its own copies, which an update that moves the base out leaves whole (6.3).
4. **Fetch and check out its start** as today (`../domain/worker/checkouts-prepare.md`), the check out keeping ignored files as in 5.2, step 3, with git's stat check reduced for it alone (6.4): git writes only the files whose contents differ from the base's head, with new mtimes, and leaves `target/` and every other ignored file as the hook left them.
5. **Refresh its index** with git's own, unreduced check (6.4), so every later git of the hold, the worker's and the run's, checks as git does by default.

- **Only the changed crates rebuild,** as measured (section 2): an unchanged file keeps the mtime the hook's build saw, and a written one is newer than every output, so cargo rebuilds the crates it reaches, where the toolchain and the build's environment are the hook's. A toolchain the repository names changes with a landing, and the next update builds with it; one changed on the machine alone makes copies rebuild until the next update.
- **A start far from the head pays its difference:** a saved start from several landings back, a goal's branch (section 8), an older pin. It is never wrong: every file the check out writes is rebuilt, whatever its age.
- **Every start of a run takes it:** a task's first, a saved or resumed one made from nothing, a repair's, a resolution's, and a chat's copy when first made. A hold's repositories are each copied or made as their own remote allows. A job's checkout is made as today (section 12).
- **A kept workspace stays as it is:** one kept or held for its run is taken up as `../domain/worker/checkouts.md`, section 26 has it, with no copy.
- **Every later check out of the hold keeps ignored files,** a merge's base checked out, a catch-up's, a pre-merge recheck: the hold is one workstream's, its ignored files the base's or its own build's, and its next hold copies afresh (section 7), so nothing ignored crosses holds.

### 6.2 Copies and updates in order

- **The worker orders them:** it starts each copy of a base itself, so its checkout domain knows which copies are reading a base and holds the base while they do. An update's moves into place (5.2, step 8) wait for the base's copies in flight to end, 4 to 6 s each for fabrig; a copy asked meanwhile waits for the moves, a moment. Each wait counts against its operation's deadline.
- **No file lock in the worker:** only a reader outside it needs one, CI's (section 10), with an exchange of names in place of the two moves; skein's files have neither a shared lock nor an exchange (`skein/docs/design/runtime/kernel-files.md`, section 2), so they come into skein with that increment.

### 6.3 Copies that clone

- **Clone or nothing:** each file is cloned, never copied byte by byte, since a byte copy of 56 GB would cost more than the build it saves. A copy that fails to clone a file fails, its workspace is made from nothing as today, and the worker's log says why.
- **Known at the start:** the worker clones a file within its root at its start, and keeps no base where it can't, saying why once in its log (`EOPNOTSUPP`, or `EXDEV` across filesystems). XFS with reflink, btrfs and APFS clone; ext4 doesn't.
- **Its mechanism** is the machine's `cp -a --reflink=always`, run as git's processes are run (`../protocol/git.md`, section 3), or skein's files cloning each file: 13.3.
- **The contents travel with the copy:** what the base's git directory holds of its head's contents, the copy carries, and the rest is in the store, which the workspace borrows as the base does (5.2, step 4). So a check out fetches only the contents its start adds, and every later operation of the hold finds the base head's contents without the forge. Copying them, rather than borrowing the base's directory through alternates, keeps a workspace whole when an update moves the base out from under it. Nothing more is promised offline: history the store lacks is fetched as today.

### 6.4 The copied index

- **A copy changes every file's inode and ctime** and keeps its mtime and size, so git's default check finds every entry of the copied index changed by its stat, and would rewrite every file at a forced check out, defeating the copy.
- **So one check out checks less:** the check out of 5.2, step 3 and of 6.1, step 4 runs with `-c core.checkStat=minimal -c core.trustctime=false`, which compare a file's whole-second mtime and size alone. It is safe there: a copy's files are exactly what the base's index says, which the base's update checked in full (5.2, step 6), and nothing else has written them.
- **Then git's whole check:** the refresh after it (6.1, step 5) re-reads each file whose stat changed, so the index records the copy's own stat, and every later git of the hold, a delivery's and a save's commit among them (`../protocol/git-operations.md`, 1.7), and the run's own through its view, checks as git does by default. No delivery rests on the reduced check, and the run's `.git` needs no setting of its own: its `git status` is quick because the index it is given is fresh.
- **What it costs:** about 7 s for fabrig, once per hold, the time ops measured to re-hash every file. temper's own refresh, rewriting each entry's stat from its copied file without reading it, could save it later (section 12).
- **Recorded as a fact** of `temper-git-transcripts`, as git's other behaviours are (`../protocol/git.md`, section 3): after the copy, the seeded HEAD, the reduced check out and the refresh, an unchanged file keeps its mtime, a changed or deleted one is the start's, nothing is staged, and `git status` is clean.

### 6.5 What stays

- The workspace's layout, its two git directories and the run's view (`../domain/worker/checkouts.md`, section 3), its reach (`../domain/worker/reach.md`), which already grants its worker git directory's objects read-only, the copied packs among them, the cache keyed by workstream (`../domain/worker/checkouts.md`, section 1), saved work and kept workspaces.
- A repository with no base, a base not yet warm, and a root that can't clone files: made from nothing, as today.

## 7. A fresh copy per hold

- **Each hold of a repository with a base copies it afresh,** a workstream's later run included, where today it would reset its cached checkout: the workstream's own outputs go with the old copy, and the compile cache, where the deployment has one, serves what it built already. A leaf change rebuilds in about 10 s for fabrig without it.
- **So `TEMPER_INTERNAL_WORKSPACE_REUSE` goes for good** (the user, 2026-12-16), in the change that brings the copies (section 11, part 3): the variable, its look at a workspace's first hold, its keeping of `workspaces` and `gitdirs` across a start, their tests, and `../domain/worker/checkouts.status.md`'s departure for it. Its purpose, a workspace that acts as a long-lived build directory, is the base's, for each repository whose project lands the hook; a repository without one has its workspaces made from nothing, as every deployment that never set the variable has them today. What crosses workstreams is then the base, which no confined run can write, never a workspace a run wrote (3.3).

## 8. Goal branches

- **A goal's branch copies its repository's base,** at the landing branch's head, and its workspaces pay the goal's difference from main: cheap while the goal stays close to main, as most do.
- **A long-lived goal pays its own difference** at each hold, as every hold pays its whole build today. A base per goal branch is later (section 12).

## 9. Third-party crates for confined runs

- **A confined run can't fetch them** where its builds look: its `HOME` and `TMPDIR` are its scratch, and its reach grants no cache (`../domain/worker/reach.md`, sections 6 and 7).
- **The warm hook fetches main's** into the `CARGO_HOME` the agents' environment names (4.2), where a confined run reads them if its reach grants them. A change that adds a crate main lacks still needs it fetched, as today.
- **That grant is not designed yet:** `confinement.md`, 6.2 drafts a read-only cache that `../domain/worker/reach.md` doesn't carry, and cargo's own needs from it, its package cache's lock and its credentials file beside the registry, decide what may be granted (13.2).

## 10. CI from the worker's base

Later, and the user's choice: CI copies the worker's base in place of its own reference checkout.

- **The gate's `$CI_GATE`** copies `bases/<token>/tree` and seeds its own git as 6.1 does, reading the base under a shared lock, and compares the base's `head` with its round's base.
- **What it needs:** the base at a path that stays; a lock file beside it that outlives each update; the update put in place by an exchange of names under the lock's exclusive hold, so a reader outside the worker never sees a half-moved base; and a hook that builds what the gate builds, as fabrig's does (4.1). skein's files gain the shared lock and the exchange first (6.2). A runner on the worker's machine, in its account, reads it as the worker does.
- **Then the reference checkout and its timer go** from dev.fabrig.ai.

## 11. Its parts, and how each is checked

1. **The `warm` hook's contract** in `../protocol/hooks.md`: its moment, its `[warm]` table, how it runs and its departure (section 4). Then fabrig's `.temper/hooks/warm`, the file alone, its table only once its workers and engine read it. Checked: the reader's tests for the table, temper's `.temper/` check taking the hook, and the hook, run by hand in a reflink copy of a checkout, leaving the gate's build commands nothing to compile.
2. **The warm job and the base** (sections 3 and 5): jig's job for a named worker first, then the engine following each landing branch and sending warm jobs, then the worker's base. Checked in jig's world: a job for a named worker goes to that worker alone, and waits for it while it is away. In the engine's: a warm job to each worker that declared the kind at each move, one at a time per worker and repository, the next at the newest tip, and a catch-up from a hello. In the checkout world on fake git and disk (`temper/tests/worker/checkout`): a first warm; an update; a failed hook, a failed tree check and a cancelled update each leaving the old base; a head without the hook retiring the base; a restart keeping a whole base and setting aside `warming` and a base whose `head` doesn't read; a store set aside taking its base. Then an update's figures on dev.fabrig.ai.
3. **Workspaces copied from it, and `TEMPER_INTERNAL_WORKSPACE_REUSE` gone** (sections 6 and 7), in one change. Checked in the checkout world: a hold with a base copies; one with no base, a base not yet warm or a root that can't clone makes from nothing; a kept workspace is taken up with no copy; copies and an update's moves keep their order; the reuse tests go with the variable. The fact of 6.4 against real git. On dev.fabrig.ai: a prepare's time, a leaf change's first build, `git status` in the run's git, and a delivery holding an edit made within a second of the prepare.
4. **CI from the base** (section 10), skein's shared lock and exchange first.

## 12. Later

- **A base per goal branch,** for long-lived goals (section 8).
- **Jobs' checkouts from a base,** a trial's first, since it builds (`../domain/worker/jobs.md`, section 2, kind 9); a job's directory is laid out apart (`../protocol/tooling.md`, section 3).
- **temper's own index refresh,** each entry's stat rewritten from its copied file without reading it, saving 6.4's 7 s.
- **Overlayfs or btrfs snapshots,** which avoid even the copy, but need mounts or a given filesystem (`warm-bases.notes.md`, section 2).
- **macOS,** where APFS clones files (`cp -c`, `clonefile`), with `macos.md`.

## 13. Open questions

### 13.1 The base's contents for its copies

Recommended: the copy carries what the base's git directory holds, and the store what it already held (6.3), local and whole. Alternative: the store keeps each head's contents, `../domain/worker/checkouts.md`, section 30's *File contents fetched once per checkout*, which would help every workspace but changes the store's blob-less rule (section 2 there).

### 13.2 Crates for confined runs

Recommended: carry `confinement.md`, 6.2's read-only cache into `../domain/worker/reach.md` as the registry's paths alone, named by the worker's configuration, never `CARGO_HOME`'s credentials, and let the warm hook fill them (section 9), once a confined build with the deployed toolchain shows cargo works with them read-only. How dev.fabrig.ai's worker gives confined runs main's crates today isn't recorded here.

### 13.3 The copy's mechanism

Recommended first: `cp -a --reflink=always`, proven on dev.fabrig.ai, one process under the disk deadline, refusing to fall back to a byte copy. Alternative: skein's files cloning file by file (`FICLONE`), no program needed, at the cost of a walk of the tree in the worker, which macOS's `clonefile` would want anyway.

### 13.4 A failed warm told beyond the log

Recommended: the worker's row says each base's head and its last failure; a finding for a hook that fails at several heads running is later.

### 13.5 Disk

With the hook the only switch (3.1), every worker whose root clones keeps a base for each repository that lands one: about one full build's space each, physical, beside what copies share. A workspace's own build costs as much today, so a worker holding one workspace of the repository spends no more. A copy costs only what a run rewrites physically, but XFS project quotas charge a clone in full, its logical size, so a deployment that bounds workspaces by project quota can't use copies. `TEMPER_WORKER_DISK_BUDGET` samples the filesystem's free bytes (`../protocol/configuration/worker.md`, section 2), so admission sees a base's space and barely a copy's. Recommended: the deployment's docs say so; nothing in temper changes.

### 13.6 The first warm's time

Recommended: silent, the hooks' ceiling, 3,600 s unless an owner sets it (`../protocol/hooks.md`, 2.3). A first warm from nothing with a cold compile cache may need more, and a killed warm is discarded whole (5.2), so it would fail the same way at every move: its owner raises the ceiling and the hook's `timeout_seconds`. Alternative: a first warm alone keeps what a killed build left, and the next move builds on it.

### 13.7 Warm jobs where no hook is

Each move of each repository's landing branch sends a warm job to each worker that declared the kind (5.1), and for a repository without the hook each ends at once, after a fetch and a read of one tree, but holding a place meanwhile. Recommended: so, as a merge or a close job is made with no forge read deciding (`../protocol/hooks.md`, 4.2); if a deployment shows the cost, the engine sends none for a repository whose last warm job found no hook until a landing changes `.temper/hooks/`. Alternative: the engine reads whether the new head holds `.temper/hooks/warm`, as it reads the home repository's `.temper/` at its tip (`../domain/forge/temper-dir.md`), and sends warm jobs only where it does.
