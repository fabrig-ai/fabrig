# landing-settings: status

2026-12-01. Where the tree's code lags or departs from [landing-settings.md](landing-settings.md).

- **Not yet:** 1.1: `ProjectLanding` still names `merge_job`, `close_job` and `check_timeout_ms` as tombstones, in the store's text and the client wire's [in flight: change 29273].
- **Not yet:** 1.1: a settings file at format 1 still has the three ignored with a notice, and only one at format 2 refuses them [in flight: change 29274].


- **Not yet:** 1.1: kind 4 has no `wait` [in flight: change 8587].
- **Not yet:** 1.2: adoption's checks under `turn` of each gate's workflow and its triggers, of a reporting gate's workflow declaring `temper_tests` (left with the others by the user's word, goal 4045), and of the forge's autodetect and allowance of a manual merge.
- **Departs:** 1.1: `turn` is refused for every repository on GitHub
  (`temper-engine-domain-forge/src/landing.rs`, `project_landing`), not only
  where temper cannot fast-forward main, because GitHub's turn is not built.
