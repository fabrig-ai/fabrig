# temper-dir: status

2026-11-30. Where temper's code lags or departs from [temper-dir.md](temper-dir.md).

- **Not yet:** 2: at `forge.judge_projects` revision rows, a new
  project's `.temper` revision read is neither queued nor refused.
- **Not yet:** 3.1: no repository's own revision is read or kept [in flight: change 26484].
- **Not yet:** 4, 5: no change is covered by `ci.toml`, and none waits
  for an owner's approval with `temper_dir_sign_off` off [in flight: change 26485].

- **Design departs:** 2: a home without method is not watched for moves; a
  first `.temper/ways.toml` added from outside temper is read at the next
  engine start or the next landing temper sees on that home, so a project
  without `ways.toml` runs exactly as before (the goal's requester, 2026-11-28).
- **Design departs:** 4: before comparing, the step a change may join a turn
  or land at reads, pinned to the change's head and its base's tip, whether
  either holds method; where neither does it makes no comparison and the
  change lands as before, so a project without `ways.toml` makes no comparison
  it didn't (the goal's requester, 2026-11-28).
