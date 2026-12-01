# temper-dir: status

2026-12-01. Where temper's code lags or departs from [temper-dir.md](temper-dir.md).

- **Not yet:** 2: at `forge.judge_projects` revision rows, a new
  project's `.temper` revision read is neither queued nor refused.
- **Not yet:** 3: a home's and a repository's read judged laid on
  itself. [in flight: change 29603]
- **Not yet:** 4: the tree that will land judged again laid on the tree
  below where it faults laid on nothing, and a search's probes laid on
  the round's base. [in flight: change 29604]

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
