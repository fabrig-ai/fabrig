# temper-dir: status

2026-11-30. Where temper's code lags or departs from [temper-dir.md](temper-dir.md).

- **Not yet:** 2: at `forge.judge_projects` revision rows, a new
  project's `.temper` revision read is neither queued nor refused.
- **Not yet:** 4: a fault at a change's own head repairs whatever the
  base's tip holds, and a fault at a turn's candidate holds every covered
  member with no repair: the tree below is never judged and no suspect
  is searched [in flight: change 27020].
- **Not yet:** 5: `temper_dir_sign_off` is off by default, refused
  where no owner can sign, and asked of every forge where it is on
  [in flight: change 27021].
- **Not yet:** 5: the sign-off covers what the check covers alone: a
  change touching `.temper/`, hooks among them, in a project whose tips
  hold no method compares nothing and waits for no owner
  [in flight: change 27036].

- **Design departs:** 2: a home without method is not watched for moves; a
  first `.temper/ways.toml` added from outside temper is read at the next
  engine start or the next landing temper sees on that home, so a project
  without `ways.toml` runs exactly as before (the goal's requester, 2026-11-28).
- **Design departs:** 4: before comparing, the step a change may join a turn
  or land at reads, pinned to the change's head and its base's tip, whether
  either holds method; where neither does the check makes no comparison and
  the change lands as before, so a project without `ways.toml` makes no
  comparison for the check it didn't (the goal's requester, 2026-11-28). The
  owners' sign-off, on by default and covering hooks since the requester's
  word of 2026-11-30, compares where it is in force and either tip holds
  `.temper/` (section 5).
