# release: status

2026-11-26. Where temper's code lags or departs from [release.md](release.md).

5.1's workflow, `.github/workflows/release-macos.yml`, is built, its
strip and ad hoc signature with it, and has not yet run: no dispatch
has shown that a cold build with the bundle embedded fits its job's 120
minutes, that the file Xcode's `strip` leaves verifies under the
signature `codesign` remakes, or that its checks pass on that file on
the runner. Its first dispatch follows landing.

Section 3's `temper-version` is present: its build script reads the
commit and whether tracked files differ, and reruns on `HEAD`, the
branch it names, the packed refs and the index, a worktree's included;
its library holds `VERSION`, `COMMIT` and `line`, and its tests hold
the commit's word and the watched paths. Every binary's `--version`
prints from it: the box's, the engine's, the worker's and the agent's
through their tables, the client's through `line`.

- **Not yet:** 2: the release's file, its symbol check and checksum. 4: `temper box`'s check of git and `/bin/sh` at
  its start; only `temper-box init` warns of a missing git
  (`crates/temper-box-shell/src/init.rs`). 5: `scripts/release.sh`. 6: the walk on a
  fresh machine.
- **Not yet:**
  - 4: a run offered `list` or `search` with no `rg` is not refused at
    its start, naming ripgrep; each listing and search fails mid-run
    instead [in flight: change 30475].
  - 1 and 4: the box fetches no ripgrep where its agents would find
    none [in flight: change 30476].
