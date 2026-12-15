# Warm workspaces from a base

Draft, 2026-12-15, from ops' work that day on a dev.fabrig.ai worker, with the user's choices; the user carries it on from here. A new workspace starts from an empty directory today (`../domain/worker/checkouts.md`, section 1), so a run's first build compiles the whole repository, and for fabrig that is most of a run's wait before its first edit is checked. Ops kept a reference checkout warm at main outside temper and copied it by reflink into each CI job, and the gate went from compiling to finding everything fresh. This draft takes that into the worker: a warm base per repository and landing branch, kept by the worker, which each new workspace copies.

It answers `../domain/worker/checkouts.md`, section 30's *A workspace kept past its workstream* another way: a workspace stays its workstream's, and what crosses workstreams is the base, which no run writes. It adds a fifth moment, `warm`, to `hooks.md`'s four (3.1), and departs for that hook alone from `../protocol/tooling.md`, section 2's *Only what its checkout holds*. Its reasons, what was measured and the alternatives weighed are in `warm-bases.notes.md`.

## 1. In one page

- **A base per repository and landing branch** (section 3): a work tree at the landing branch's head, with what the project's build left in it, and its git directory with its index and its files' contents, under `bases/` in the worker's root beside `stores/`. Kept and written by the worker alone, granted to no run.
- **The project says how to warm it** (section 4): `.temper/hooks/warm`, run in the base after each update, from the landing branch's version. fabrig's runs the gate's build commands. No hook, no base: today's behaviour.
- **Refreshed after each landing** (section 5), one update at a time per base: the worker copies the base, checks the new head out in the copy, runs the hook there, and swaps the copy in whole, so no workspace ever copies a half-updated base. How the worker learns of a landing is open (12.1).
- **A workspace is a copy of the base** (section 6): a reflink copy of its work tree, index and contents, then a check out of the run's start, which rewrites only the files that differ, so a build recompiles only the crates they reach. The workspace's layout, its two git directories and its reach stay as they are. A root that can't clone files makes workspaces as today.
- **A fresh copy per hold** (section 7): with copies this cheap, each hold of a repository with a base copies it afresh, and `TEMPER_INTERNAL_WORKSPACE_REUSE` goes.
- **CI copies the worker's base later** (section 10), in place of its own reference checkout (the user's choice).

## 2. What it's built from

On a dev.fabrig.ai worker, outside temper, as of 2026-12-15 (figures and detail: `warm-bases.notes.md`, section 1):

- **A reference checkout of main:** shallow git, a work tree and `target/`, about 56 GB logical, built with the gate's build commands (`cargo nextest run --workspace --no-run`, `cargo clippy --workspace --all-targets` and the wasm32 clippy), on XFS with reflink. Its git sets `core.checkStat=minimal` and `core.trustctime=false`, so `git status` after a copy takes about 150 ms, where re-hashing every file took 7 s.
- **Updated each minute that main moved:** a reflink copy of the reference, main checked out in it, `cargo fetch --locked`, the gate's builds (15 to 36 s, a shared compile cache serving most), then the copy and the reference swapped by an exchange of names under an exclusive lock, and the old one deleted.
- **The gate copies it** into a job directory under a shared lock (4 to 6 s for 56 GB, almost no physical space), fetches and checks out the candidate, runs its steps and deletes the copy. A landing's gate took 1 min 23 s with nothing compiled: clippy 2 s, the focused tests 9 s on 16 of 496 packages.
- **Why it works:** cargo judges a source fresh by its mtime; a reflink copy keeps mtimes, and a check out rewrites only the files that changed, so only their crates rebuild. cargo's fingerprints don't depend on the checkout's path, once the tests that compiled their path in stopped doing so (cf7b7aadc1). A change an implementer already built is served by the compile cache. A leaf change in a copy rebuilt in 10 s once temper-version's debug builds stopped reading git (0aa7bc8821); it took 26 s before.

## 3. The base

### 3.1 One per repository and landing branch

- **Its key** is the repository's remote and its landing branch, the one its item names (`../domain/worker/checkouts-prepare.md`, section 2): main, for fabrig. A goal's branch takes its repository's landing branch's base (section 8).
- **Which repositories have one:** those whose landing branch's head holds an executable `.temper/hooks/warm` (section 4), on a worker whose root clones files (6.3). Any other has none, and its workspaces are made as today.
- **Its first warm** is an update from nothing (5.2), made when the worker first learns of its landing branch's head (12.1). Until that warm ends whole, workspaces are made as today.

### 3.2 Where it sits

```
the worker's root
├── stores/<token>/          as today (../../protocol/git.md, section 2)
├── bases/<token>/           a base, named by its key's token in decimal, kept across starts
│   ├── tree/                the work tree at its head, with what the hook left, and a .git as a run's (6.4)
│   ├── git/                 its worker's git directory, bare, borrowing the store
│   ├── home/                the hook's HOME and TMPDIR, private
│   └── head                 the head it was warmed at, and when, written last
├── warming/<token>/         a base being updated, swapped with bases/<token> once warm
└── …                        workspaces, gitdirs, making, trash and the rest, as today
```

- **Its token** is its key's: the first eight bytes, read big-endian, of the SHA-256 digest of the remote's bytes, a NUL and the branch's, as a store's is its remote's (`../domain/worker/checkouts.md`, section 2), so a restart finds each base under the name it had.
- **Kept across starts,** as a store is (`../protocol/git.md`, section 2): a cache whose loss costs one warm. `warming` is set aside at each start, as `making` is, and so is a base whose `head` is missing or doesn't read, which was never swapped in whole.
- **Its git directory borrows its store** through relative alternates, as a workspace's does (`../protocol/git-operations.md`, 1.2), at the same depth in `bases` and `warming`, so a swap moves it whole and it still reads.
- **Its worker git directory is the worker's,** named by each operation as a workspace's is (`../protocol/git.md`, section 3), and the `.git` in its tree is a view written as a run's is (`../protocol/git-operations.md`, 1.13), so the hook's git sees the head, clean, as a run's does.

### 3.3 Written by the worker alone

- **No run is granted it:** it is beneath the worker's root, of which a run's reach grants only its own workspace and borrowed objects (`../domain/worker/reach.md`, section 2). A workspace copied from it is an ordinary workspace, granted as any.
- **The hook writes it:** the hook is the project's landed code, run in the worker's account as a merge or a close job's hook is (4.2), so what it leaves in the base reaches every workspace copied from it, as main's code does.

## 4. The warm hook

### 4.1 Its contract

- **`.temper/hooks/warm`,** an executable file or a link to a hook beside it, as `hooks.md`, 3.1 has every hook, taken from the base's new head, the landing branch's version (`hooks.md`, 3.2): a change to it reaches the base once it lands.
- **Run in the base being updated,** `warming/<token>/tree`, after its check out (5.2), with its moment, `warm`, as its one argument. Exit 0 makes the update whole. Any other exit, or its time running out, discards the update, and the base stays at its previous head.
- **What it builds is the project's:** what a run's first build would, so that each copy finds those outputs fresh. fabrig's runs `cargo fetch --locked` and the gate's build commands (section 2), the same ones, so a run in its copy and a gate in its own (section 10) find the same outputs fresh.
- **What it must not do:** make its outputs depend on the checkout's path or its git state, since every copy has another path and another git directory (6.4). fabrig's tests that compiled their path in (cf7b7aadc1) and temper-version's debug builds that read git (0aa7bc8821) were such: each made every copy rebuild most of the workspace. The hook's head says so, as `hooks.md`, 3.1 has each hook's head say its contract.

### 4.2 How it runs

- **As a job's command runs** (`../protocol/tooling.md`, section 2): in the worker's account, its process tree contained and killed whole at its time, its output to the worker's log, bounded as a job's (`../domain/worker/output.md`), with no credential and no token.
- **Unconfined** (the user, 2026-12-15): no Landlock reach, as no job has one (`../domain/worker/reach.md`, section 1). It is landed code, the trust a merge or a close job's hook already has, run on each worker that keeps the base.
- **Its environment** is the agents' (`../protocol/configuration/worker.md`, section 2), so that `PATH`, the toolchains and the caches it names (`CARGO_HOME` among them) are the ones a run builds with, with `HOME` and `TMPDIR` the base's private `home/`.
- **Its network** is the machine's, as a job's is, and unlike a job's command it may use it: it fetches what main's build needs, third-party crates among them, which a confined run can't (section 9). This departs from `../protocol/tooling.md`, section 2's *Only what its checkout holds* for this hook alone (the user, 2026-12-15).
- **Its time:** `.temper/hooks/config.toml`'s `[warm]` `timeout_seconds`, never past the hooks' ceiling (`hooks.md`, 3.4); unset, the ceiling, since a first warm from nothing builds everything (12.9).

## 5. Kept at the head

### 5.1 When

- **After each move of the landing branch's tip,** by temper or by anyone, the worker updates the base to the new head. How it learns of a move is open (12.1); whatever tells it, it acts the same.
- **One update at a time per base,** the next taking the newest tip, as a tier does (`../domain/after-landing-runs.md`, section 2): a move during an update makes one more once it ends, at the newest head then, so one update covers every landing since the last.
- **Beside the worker's work:** an update builds as a run does, so it takes one of the worker's places while it runs (12.1).

### 5.2 How

1. **Copy** `bases/<token>` to `warming/<token>` by reflink (6.3), the base read under its shared lock (6.2). With no base yet, make `warming/<token>`'s git directory and tree as `Make` and `Clone` make a workspace's (`../protocol/git-operations.md`, 1.1 and 1.2).
2. **Fetch** the new head into the store and point the base's git at it, as a prepare's fetch does (`../protocol/git-operations.md`, 1.3).
3. **Check it out,** removing untracked files and keeping ignored ones, as a chat's copy's check out does (`../protocol/git-operations.md`, 1.16), with the stat settings of 6.4: git writes only the files that differ, fetching their contents into the base's git directory.
4. **Fetch the rest of its contents:** every file's of the head that the base's git directory lacks, as `Contents` fetches a tree's (`../protocol/git-operations.md`, 1.15), so that a copy carries every file's contents (6.3).
5. **Run the hook** (section 4).
6. **Pack** the base's git directory, where it is due, as a workspace's (`../domain/worker/checkouts.md`, section 4).
7. **Write `head`,** then **swap** `warming/<token>` and `bases/<token>` by an exchange of names (`renameat2`'s `RENAME_EXCHANGE`) under the exclusive lock (6.2), and move the old one to `trash`, which the sweep empties.

- **Never half-updated:** a copy reads a base only once it has been swapped in whole. An update that fails at any step, or is cancelled by a stop, moves `warming/<token>` to `trash` and leaves the base as it was.
- **Each step under its operation's deadline,** the forge's or the disk's (`../domain/worker/checkouts.md`, section 6), and the hook under its own (4.2).
- **Told in the worker's log:** each update's base, the heads it moved from and to, each step's time and how it ended. A hook that fails leaves the base where it was: later workspaces copy that older head and pay the difference, and the next move tries again. How a failure is told beyond the log is open (12.6).

## 6. A workspace from a base

### 6.1 Its prepare

A repository of a run's hold whose key has a base, on a root that clones files, is copied from the base where `Make` and `Clone` make it from nothing today:

1. **Copy** `bases/<token>/tree` to `workspaces/<workspace>/<repository>` by reflink, keeping each file's mode and mtime, the base under its shared lock (6.2).
2. **Make its worker's git directory** as `Clone` does (`../protocol/git-operations.md`, 1.2), then copy into it the base's `index` and the packs of its `objects/pack` by reflink, under the same lock: its own copies, which an update that swaps the base out leaves whole (6.3).
3. **Fetch and check out its start** as today (`../domain/worker/checkouts-prepare.md`), the check out keeping ignored files as in 5.2, step 3: git writes only the files whose contents differ from the base's head, with new mtimes, and leaves `target/` and every other ignored file as the hook left them.
4. **The view** is written over the `.git` the copy carried (`../protocol/git-operations.md`, 1.13), its alternates naming the workspace's own worker git directory.

- **Only the changed crates rebuild:** an unchanged file keeps the mtime the hook's build saw, and a written one is newer than every output, so cargo rebuilds the crates it reaches and nothing else.
- **A start far from the head pays its difference:** a saved start from several landings back, a goal's branch (section 8), an older pin. It is never wrong: every file the check out writes is rebuilt, whatever its age.
- **Every start of a run takes it:** a task's first, a saved or resumed one, a repair's, a resolution's. A job's checkout is made as today (section 11).
- **A kept workspace stays as it is:** one kept for its run is taken up as `../domain/worker/checkouts.md`, section 26 has it, with no copy.

### 6.2 The lock

- **Shared for a copy, exclusive for a swap,** on a lock file beside the base, `bases/<token>.lock`, as the reference checkout's on dev.fabrig.ai is (`flock`), so a reader outside the worker, CI's (section 10), keeps the same rule as the worker's own copies.
- **A copy waits** for a swap in flight, a moment; **a swap waits** for the copies reading, 4 to 6 s each for fabrig. Each wait is within its operation's deadline.

### 6.3 Copies that clone

- **Clone or nothing:** each file is cloned, never copied byte by byte, since a byte copy of 56 GB would cost more than the build it saves. A copy that fails to clone a file fails, its workspace is made from nothing as today, and the worker's log says why.
- **Known at the start:** the worker clones a file within its root at its start, and keeps no base where it can't, saying why once in its log (`EOPNOTSUPP`, or `EXDEV` across filesystems). XFS with reflink, btrfs and APFS clone; ext4 doesn't.
- **Its mechanism** is the machine's `cp -a --reflink=always`, run as git's processes are run (`../protocol/git.md`, section 3), or skein's files cloning each file: 12.4.
- **The contents travel with the copy:** the base's git directory holds every file's contents of its head (5.2, step 4), and the copy carries its packs, so a check out fetches only the contents its start adds, and every later operation of the hold finds the base head's contents in the workspace's own git directory. Copying the packs, rather than borrowing the base's directory through alternates, keeps a workspace whole when an update swaps the base out from under it.

### 6.4 The copied index

- **A copy changes every file's inode and ctime** and keeps its mtime and size, so git's default stat check would find every entry changed and re-hash every file: 7 s for fabrig, at every `git status`.
- **So a warm repository's git checks less:** `core.checkStat=minimal` and `core.trustctime=false`, under which git compares a file's whole-second mtime and size alone:
  - added to `../protocol/git.md`, section 3's settings for each invocation in the base's and in a copied repository's git directories (12.7);
  - written into the run's `.git/config` when the view first makes it (`../protocol/git-operations.md`, 1.13), and into the base's, so the run's own `git status` reads the copied index in about 150 ms. The run may change its own; that costs only its time.
- **Nothing edited goes unseen:** git's rule for racy entries, those written within the index's own second, must still find an edit by its contents under these settings, so that no delivery's commit misses one. The design records it as a fact of `temper-git-transcripts`, as git's other behaviours are recorded (`../protocol/git.md`, section 3).

### 6.5 What stays

- The workspace's layout, its two git directories and the run's view (`../domain/worker/checkouts.md`, section 3), its reach (`../domain/worker/reach.md`), its store, the cache keyed by workstream (`../domain/worker/checkouts.md`, section 1), saved work and kept workspaces.
- A repository with no base, a base not yet warm, and a root that can't clone files: made from nothing, as today.

## 7. A fresh copy per hold

- **Each hold of a repository with a base copies it afresh,** a workstream's later run included, where today it would reset its cached checkout: the workstream's own outputs go with the old copy, and the compile cache, where the deployment has one, serves what it built already. A leaf change rebuilds in about 10 s for fabrig without it.
- **So `TEMPER_INTERNAL_WORKSPACE_REUSE` goes** once copies serve dev.fabrig.ai (12.5): its look, its keeping of `workspaces` and `gitdirs` across a start, and `../domain/worker/checkouts.status.md`'s departure for it. Its purpose, a workspace that acts as a long-lived build directory, is the base's, and the concern that kept it off by default doesn't arise: what crosses workstreams is the base, which no run writes, never a workspace a run wrote.

## 8. Goal branches

- **A goal's branch copies its landing branch's base,** and its workspaces pay the goal's difference from main: cheap while the goal stays close to main, as most do.
- **A long-lived goal pays its own difference** at each hold, as every hold pays its whole build today. A base per goal branch is later (section 11).

## 9. Third-party crates for confined runs

- **A confined run can't fetch them** where its builds look: its `HOME` and `TMPDIR` are its scratch, and its reach grants no cache (`../domain/worker/reach.md`, sections 6 and 7).
- **The warm hook fetches main's** into the `CARGO_HOME` the agents' environment names (4.2), which a confined run reads where its reach grants it. A change that adds a crate main lacks still needs it fetched, as today.
- **That grant is not designed yet:** `confinement.md`, 6.2 drafts a read-only cache that `../domain/worker/reach.md` doesn't carry (12.3).

## 10. CI from the worker's base

Later, and the user's choice: CI copies the worker's base in place of its own reference checkout.

- **The gate's `$CI_GATE`** copies `bases/<token>/tree` under the shared lock (6.2), with git of its own as today, and compares the base's `head` with its round's base.
- **What it needs from this draft:** the base at a path that stays, the lock's rule, `head`, and a hook that builds what the gate builds, as fabrig's does (4.1). A runner on the worker's machine, in its account, reads it as the worker does.
- **Then the reference checkout and its timer go** from dev.fabrig.ai.

## 11. Later

- **A base per goal branch,** for long-lived goals (section 8).
- **Jobs' checkouts from a base,** a trial's first, which builds (`../domain/worker/jobs.md`, kind 9): a job's directory is laid out apart (`../protocol/tooling.md`, section 3).
- **Overlayfs or btrfs snapshots,** which avoid even the copy, but need mounts or a given filesystem (`warm-bases.notes.md`, section 2).
- **macOS,** where APFS clones files (`cp -c`, `clonefile`), with `macos.md`.

## 12. Open questions

- **12.1 How the worker learns of a landing.** The user settles it later. Recommended: **the engine tells it.** The engine already follows each landing branch's tip, moved by temper or by anyone (`../domain/after-landing-runs.md`, section 2), and only an assignment gives a worker the identity that a fetch and a check out of contents need (`../domain/worker/checkouts.md`, section 26: the worker holds no identity until one grants it). A job of a new kind sent to each worker that keeps the base would carry that identity, take a place while it builds (5.1) and be seen as any job; placing a job on a named worker would be new to jig. Alternatives: the worker polls the forge, which needs a standing identity on the worker, which the design keeps off it; or a prepare whose landing pin is past the base's head starts an update after it, with that hold's identity, which needs no engine work but rides on a hold, and leaves the first workspace after each landing on the older base.
- **12.2 The base's contents for its copies.** Recommended: the copy carries the base's packs (6.3), local and whole. Alternative: the store keeps each head's contents, `../domain/worker/checkouts.md`, section 30's *File contents fetched once per checkout*, which would help every workspace but changes the store's blob-less rule (section 2 there).
- **12.3 Crates for confined runs.** Recommended: carry `confinement.md`, 6.2's read-only cache into `../domain/worker/reach.md`, a path the worker's configuration names, and let the warm hook fill it (section 9). How dev.fabrig.ai's worker gives confined runs main's crates today isn't recorded here.
- **12.4 The copy's mechanism.** Recommended first: `cp -a --reflink=always`, proven on dev.fabrig.ai, one process under the disk deadline, refusing to fall back to a byte copy. Alternative: skein's files cloning file by file (`FICLONE`), no program needed, at the cost of a walk of the tree in the worker, which macOS's `clonefile` would want anyway.
- **12.5 Retiring `TEMPER_INTERNAL_WORKSPACE_REUSE`** (section 7). Recommended: yes, once dev.fabrig.ai has run on copies for a few days and its figures hold.
- **12.6 A failed warm told beyond the log.** Recommended: the worker's row says each base's head and its last failure; a finding for a hook that fails at several heads running is later.
- **12.7 Which git checks less.** Recommended: only the base's and copied repositories' git directories (6.4), so no other repository's git changes. Alternative: every invocation, one rule everywhere.
- **12.8 Disk quotas.** A copy costs only what a run rewrites physically, but XFS project quotas charge a clone in full, its logical size, so a deployment that bounds workspaces by project quota can't keep bases. `TEMPER_WORKER_DISK_BUDGET` samples the filesystem's free bytes (`../protocol/configuration/worker.md`, section 2), which a clone barely spends. Recommended: the deployment's docs say so; nothing in temper changes.
- **12.9 The first warm's time.** Recommended: unset, the hooks' ceiling, 3,600 s unless an owner sets it (`hooks.md`, 3.4). A first warm from nothing with a cold compile cache may need more, and a killed warm is discarded whole (5.2), so it would fail the same way at every move: its owner raises the ceiling and the hook's `timeout_seconds`. Alternative: a first warm alone keeps what a killed build left, and the next move builds on it.
