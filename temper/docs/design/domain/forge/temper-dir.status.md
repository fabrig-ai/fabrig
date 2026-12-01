# temper-dir: status

2026-12-01. Where temper's code lags or departs from [temper-dir.md](temper-dir.md).

- **Not yet:** 5.1: the change's `sign-off` wait names the ask alone, and `change show` prints a queue place in its stead [in flight: change 29289].
- **Not yet:** 5.3: the change's panel shows no sign-off, before the landing or after it [in flight: change 29290].
- **Not yet:** 2: at `forge.judge_projects` revision rows, a new
  project's `.temper` revision read is neither queued nor refused.

- **Design departs:** 2: a home without method is not watched for moves; a
  first `.temper/ways.toml` added from outside temper is read at the next
  engine start or the next landing temper sees on that home, so a project
  without `ways.toml` runs exactly as before (the goal's requester, 2026-11-28).
- **Design departs:** 4: before walking, the step a change may join a turn
  or land at reads, pinned to the change's head and its base's tip, whether
  either holds method; where neither does the check walks nothing and
  the change lands as before, so a project without `ways.toml` reads no
  tree for the check it didn't (the goal's requester, 2026-11-28). The
  owners' sign-off, on by default and covering hooks since the requester's
  word of 2026-11-30, walks where it is in force and either tip holds
  `.temper/` (section 5).
