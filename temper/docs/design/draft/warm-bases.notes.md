# warm-bases: the reasons behind it

The reasons for `warm-bases.md`, from ops' work on a dev.fabrig.ai worker and the user's choices, 2026-12-15.

## 1. What was measured

- **The reference checkout** of fabrig's main: a shallow git, its work tree and `target/`, about 56 GB logical, built with the gate's build commands, on XFS with reflink. Its git sets `core.checkStat=minimal` and `core.trustctime=false`: `git status` after a reflink copy takes about 150 ms with them and 7 s without, re-hashing every file.
- **Its update,** each minute that main moved: copy the reference to a second directory by reflink, check main out, `cargo fetch --locked`, the gate's builds (15 to 36 s, a shared compile cache serving most), then swap the two by `mv -T --exchange` under an exclusive `flock`, and delete the old one.
- **The gate,** unchanged in `.forgejo/workflows/gate.yml`; the runner's `$CI_GATE` copies the reference into a job directory by reflink under a shared `flock` (4 to 6 s for 56 GB, almost no physical space), fetches and checks out the candidate, picks the packages the change reaches, runs the steps and deletes the copy. A mechanical landing's second gate took 1 min 23 s with nothing compiled (the compile cache hit every crate): clippy 2 s, the focused tests 9 s on 16 of 496 packages.
- **A leaf change** in a reflink copy of the reference: 26 s to build alone while temper-version's build script read git and reran at every commit, checkout or copy (29 units relinked); 10 s, 2 units, once debug builds stopped reading git (0aa7bc8821).
- **Why it holds:** cargo's freshness is by mtime on fabrig's toolchain (nightly's checksum freshness changes nothing there); a reflink copy keeps mtimes, and a check out rewrites only the files that changed; cargo's fingerprints don't depend on the checkout's path once the tests that compiled their path in read it when they run (cf7b7aadc1).

## 2. Alternatives weighed

- **Overlayfs, or btrfs snapshots:** they avoid even the copy, but need mounts, privileges or a given filesystem. A reflink copy needs a filesystem that clones, and nothing else, and is proven.
- **One `target/` shared by every workspace:** cargo's lock on its build directory serializes the builds of every run on the worker.
- **A workspace kept across workstreams** (`TEMPER_INTERNAL_WORKSPACE_REUSE`): it keeps what a run wrote and hands it to the next workstream, which is why it is off by default (`../domain/worker/checkouts.status.md`). A base is written by the worker and its hook alone.
- **Borrowing the base's objects through alternates,** in place of copying its packs: an update would remove what a live workspace reads.
- **The reduced stat check for every git of a copy,** as ops' reference sets it: a delivery's commit stages with `git add --all`, so an edit of the same size within the index entry's second could go unseen. The draft reduces it for the one check out after a copy, whose files are known to be the base's, then refreshes with git's whole check, about 7 s per hold for fabrig (the review of 2026-12-15).
- **temper's own refresh of a copied index,** each entry's stat rewritten from its copied file without reading it, since a reflink copy's contents are the base's: it would save those 7 s, but git has no command for it, so it is later.
- **Where the hook runs:** the user chose unconfined in the worker's account, which is how merge and close hooks already run.
- **The store keeping each landed head's contents,** in place of the copy carrying the base's packs: it would help every workspace, base or none, but ends the store's blob-less rule.
- **A first warm that keeps what a killed build left,** so the next move builds on it: a base half-built is one more state to keep apart, and an owner who needs a longer first warm raises the hook's time.
- **CI's own reference, kept:** the user chose for CI to copy the worker's base once it can, so one build serves both.

## 3. Settled with the user, 2026-12-16

- **The engine tells the worker of a landing,** by a warm job to each worker. The engine already follows branches' tips for its tiers, and only an assignment gives a worker the identity a fetch needs, so a worker polling the forge would need a standing identity the design keeps off it. A prepare that noticed main had moved would need no engine work, but would ride on a hold and leave the first workspace after each landing on the older base.
- **The hook is the only switch,** with no worker or deployment setting. A confined run can't write a base. An unconfined run can, but it already has the worker account whole: the stores, the worker's git directories and the worker's own files. So a setting guarding bases would guard nothing an unconfined run lacks. The review of 2026-12-15 had asked for an opt-in setting, as workspace reuse has. Reuse needs its own because it hands a workspace a run wrote to the next workstream, confined or not; a base is written by the worker and its hook alone.
- **`TEMPER_INTERNAL_WORKSPACE_REUSE` goes for good,** in the change that brings the copies, not after a trial: the base does what the variable was for, for every repository whose project lands the hook.
- **A warm job goes to every worker at every move, hook or none,** and its checkout decides, as a merge or a close job's does: one rule, no forge read of the engine's per repository per landing, at the cost of a job that ends at once where no hook is. Skipping repositories whose last job found none is later, if the cost shows.
- **A byte copy where the root can't clone,** where the first proposal had such a worker make its workspaces as today: the filesystem is the deployment's choice, and the worker does the best it can to honour the hook; dev.fabrig.ai's workers clone. A byte copy keeps mtimes, so it is still warm, at the cost of the whole tree's time and space at each copy. It uses `--reflink=never` rather than `auto`, so a failed clone on a root that clones is seen, not paid for quietly in space.
- **Crates for confined runs are left out.** A confined run needs main's third-party crates to build whatever its workspace started from, a copy of a base or a checkout from nothing, so where they live and how a run reaches them is confinement's (`confinement.md`, 6.2; `../domain/worker/reach.md`, section 6), not the base's. The warm hook still fetches what its own build needs.
- **The rest as recommended:** a copy carries the base's packs and the store stays blob-less; the copy is the machine's `cp -a --reflink=always`; a failed warm shows on the worker's row; disk needs a note beside the worker's disk budget and nothing else; a warm's time is the hooks' ceiling unless the repository says otherwise.

## 4. Found beside it

- **A fetched Claude Code isn't granted to confined runs.** The worker doesn't grant a Claude Code fetched into its cache directory to a confined run, and smith reports the denied exec as "the program source is not signed in through a subscription", where `../domain/worker/reach.md`, section 3 has a program that can't run reported as such, never as a sign-in. dev.fabrig.ai's worker works around it with `[programs] claude` under `/usr/local`. Worth a finding of its own; not this draft's.
