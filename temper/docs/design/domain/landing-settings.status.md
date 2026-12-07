# landing-settings: status

2026-12-07. Where the tree's code lags or departs from [landing-settings.md](landing-settings.md).




- **Not yet:** 1.1: kind 4 has no `wait` [in flight: change 8587].
- **Not yet:** 1.1 and 1.4: a project's landing and each repository's gates and tiers are built at a start alone: a kind 4 or 5 value stored, or a revision of `.temper/` taken, the home's `landing.toml` too, waits for the next start [in flight: change 38603].
- **Not yet:** 1.1, *No restart is said for a landing*: the forge's `restart` read and its "restart temper to take" lines on Deployment and in `temper ctl status`, the command itself too, remain [in flight: change 38602].
- **Not yet:** 1.2: adoption's checks under `turn` of each gate's workflow and its triggers, of a reporting gate's workflow declaring `temper_tests` (left with the others by the user's word, goal 4045), and of the forge's autodetect and allowance of a manual merge.
- **Departs:** 1.1: `turn` is refused for every repository on GitHub
  (`temper-engine-domain-forge/src/landing.rs`, `project_landing`), not only
  where temper cannot fast-forward main, because GitHub's turn is not built.
