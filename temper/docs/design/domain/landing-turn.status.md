# landing-turn: status

2026-12-07. Where the tree's code lags or departs from [landing-turn.md](landing-turn.md).


- **Not yet:** 1: the turn's merge of a member reads no comparison of
  main's tip and its candidate, so a rule by path covers every member.
- **Not yet:** 1: GitHub's turn, its
  ref fast-forwarded (kind 19), a squashed member's pull request closed
  there, and its stories on the fake GitHub.
- **Departs:** 1: `turn` is refused for every repository on GitHub
  (`temper-engine-domain-forge/src/landing.rs`, `project_landing`), not only
  where temper cannot fast-forward main, because GitHub's turn is not built.
- **Not yet:** 1: the turn compares its round pull's base commit with the
  round's base, and judges it against the train's record
  (`temper-engine-domain-forge/src/landing.rs`, `judge_turn_pull`)
  [in flight: change 40549].
