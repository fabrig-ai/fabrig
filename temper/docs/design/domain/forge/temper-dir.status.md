# temper-dir: status

2026-11-28. Where temper's code lags or departs from [temper-dir.md](temper-dir.md).

- **Design departs:** 2: a home without method is not watched for moves; a
  first `.temper/ways.toml` added from outside temper is read at the next
  engine start or the next landing temper sees on that home, so a project
  without `ways.toml` runs exactly as before (the goal's requester, 2026-11-28).
- **Design departs:** 4: before comparing, the step a change may join a turn
  or land at reads, pinned to the change's head and its base's tip, whether
  either holds method; where neither does it makes no comparison and the
  change lands as before, so a project without `ways.toml` makes no comparison
  it didn't (the goal's requester, 2026-11-28).
- **Not yet:** 4, *Two parts*: the check has its `.temper/` part alone, with no `.goal/` part [in flight: change 22950].
