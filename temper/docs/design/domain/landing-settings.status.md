# landing-settings: status

2026-11-30. Where the tree's code lags or departs from [landing-settings.md](landing-settings.md).

- **Not yet:** 1.4: no repository takes its gates, tiers and tries from its own revision's `ci.toml` at a start, and none is known as waiting [in flight: change 26487].
- **Not yet:** 1.4: kind 5's entry for a repository its file holds is not refused [in flight: change 26488].
- **Not yet:** 1.4: no gate dispatch, tier run or landing log entry records `checks` [in flight: change 26489].
- **Not yet:** 1.4: no client shows a repository's file-held rows [in flight: change 26496].
- **Not yet:** 1.4: the settings page draws no section of gates and tiers from files [in flight: change 26497].
- **Not yet:** 1.4: `see settings gates` neither names the file nor writes one out [in flight: change 26498].

- **Not yet:** 1.1: kind 4 has no `wait` [in flight: change 8587].
- **Not yet:** 1.2: adoption's checks under `turn` of each gate's workflow and its triggers, of a reporting gate's workflow declaring `temper_tests` (left with the others by the user's word, goal 4045), and of the forge's autodetect and allowance of a manual merge.
- **Departs:** 1.1: `turn` is refused for every repository on GitHub
  (`temper-engine-domain-forge/src/landing.rs`, `project_landing`), not only
  where temper cannot fast-forward main, because GitHub's turn is not built.
