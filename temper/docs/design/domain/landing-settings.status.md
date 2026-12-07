# landing-settings: status

2026-12-07. Where the tree's code lags or departs from [landing-settings.md](landing-settings.md).

- **Not yet:** 1.4 and 1.5: the forge lands no project by its home's `landing.toml`: its rules, its `[landing]` at a start, the start's line for a file it can't take, the revision it took, and a `ci.toml`'s left-out tries from it [in flight: change 38009].
- **Not yet:** 1.5: kinds 2 and 4 are not refused while the home's `landing.toml` holds [in flight: change 38012].
- **Not yet:** 1.5: `see settings landing` names no `.temper/landing.toml` in force [in flight: change 38013].



- **Not yet:** 1.1: kind 4 has no `wait` [in flight: change 8587].
- **Not yet:** 1.2: adoption's checks under `turn` of each gate's workflow and its triggers, of a reporting gate's workflow declaring `temper_tests` (left with the others by the user's word, goal 4045), and of the forge's autodetect and allowance of a manual merge.
- **Departs:** 1.1: `turn` is refused for every repository on GitHub
  (`temper-engine-domain-forge/src/landing.rs`, `project_landing`), not only
  where temper cannot fast-forward main, because GitHub's turn is not built.
