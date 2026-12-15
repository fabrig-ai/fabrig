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
- **Borrowing the base's objects through alternates,** in place of copying its packs: a swap would remove what a live workspace reads.
- **temper's own refresh of a copied index,** each entry's stat rewritten from its copied file without reading it, since a reflink copy's contents are the base's: git has no command for it, and the two stat settings do the same with git's own code.
- **Where the hook runs:** the user chose unconfined in the worker's account, which is how merge and close hooks already run and is where main's third-party crates can be fetched for confined runs.
- **CI's own reference, kept:** the user chose for CI to copy the worker's base once it can, so one build serves both.

## 3. Found beside it

- **A fetched Claude Code isn't granted to confined runs.** The worker doesn't grant a Claude Code fetched into its cache directory to a confined run, and smith reports the denied exec as "the program source is not signed in through a subscription", where `../domain/worker/reach.md`, section 3 has a program that can't run reported as such, never as a sign-in. dev.fabrig.ai's worker works around it with `[programs] claude` under `/usr/local`. Worth a finding of its own; not this draft's.
