# landing-settings: status

2026-12-07. Where the tree's code lags or departs from [landing-settings.md](landing-settings.md).




- **Not yet:** 1.1: kind 4 has no `wait` [in flight: change 8587].
- **Not yet:** 1.1, 1.4 and 1.5: the forge lands a project whose home holds no `landing.toml` by kinds 2 and 4, a repository with no `ci.toml` by kind 5, takes the sign-off from kind 4 where the home holds no file, keeps kind 4's combine and caps over the file, writes a repository's kind 5 entry out as a `ci.toml`, and refuses a kind 2, 4 or 5 value only where it differs from a file in force [in flight: change 38706]
- **Not yet:** 1.2: adoption's checks under `turn` of each gate's workflow and its triggers, of a reporting gate's workflow declaring `temper_tests` (left with the others by the user's word, goal 4045), and of the forge's autodetect and allowance of a manual merge.
- **Departs:** 1.1: `turn` is refused for every repository on GitHub
  (`temper-engine-domain-forge/src/landing.rs`, `project_landing`), not only
  where temper cannot fast-forward main, because GitHub's turn is not built.
