# landing-settings: status

2026-12-07. Where the tree's code lags or departs from [landing-settings.md](landing-settings.md).



- **Not yet:** 1.1: kind 4 has no `wait` [in flight: change 8587].
- **Not yet:** 1.2: adoption's checks under `turn` of each gate's workflow and its triggers, of a reporting gate's workflow declaring `temper_tests` (left with the others by the user's word, goal 4045), and of the forge's autodetect and allowance of a manual merge.
- **Not yet:** 1.4: *A restart said where it's needed*: the forge doesn't keep the revision a start refused to take, and nothing tells the deployment's owners which repositories wait for a start [in flight: change 37966].
- **Departs:** 1.1: `turn` is refused for every repository on GitHub
  (`temper-engine-domain-forge/src/landing.rs`, `project_landing`), not only
  where temper cannot fast-forward main, because GitHub's turn is not built.
