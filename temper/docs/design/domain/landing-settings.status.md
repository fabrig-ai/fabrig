# landing-settings: status

2026-12-07. Where the tree's code lags or departs from [landing-settings.md](landing-settings.md).

- **Not yet:** 1.1, *Moved to the deployment's limits*: the engine reads both members from kind 4, and the forge and a settings file take a value moving either. [in flight: change 37992]
- **Not yet:** 1.1, *Moved to the deployment's limits*: no start moves a stored departure into kind 22. [in flight: change 37993]



- **Not yet:** 1.1: kind 4 has no `wait` [in flight: change 8587].
- **Not yet:** 1.2: adoption's checks under `turn` of each gate's workflow and its triggers, of a reporting gate's workflow declaring `temper_tests` (left with the others by the user's word, goal 4045), and of the forge's autodetect and allowance of a manual merge.
- **Departs:** 1.1: `turn` is refused for every repository on GitHub
  (`temper-engine-domain-forge/src/landing.rs`, `project_landing`), not only
  where temper cannot fast-forward main, because GitHub's turn is not built.
