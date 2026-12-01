# temper-dir: status

2026-12-01. Where temper's code lags or departs from [temper-dir.md](temper-dir.md).

- **Not yet:** 2: at `forge.judge_projects` revision rows, a new
  project's `.temper` revision read is neither queued nor refused.
- **Not yet:** 4, and 5's *What it covers*: the categories and the
  sign-off's coverage come from the comparison's paths, a comparison
  that isn't whole being unknown, and a removal of `ci.toml` the
  comparison gives at no path is told from the tips [in flight: change
  28433].
- **Not yet:** 5, *`ci.toml` always waits for an owner*, and 6: the
  judgement refuses `ci.toml` where no owner has an account on the
  repository's forge or on the playground's, and the root gives the
  forge a live list of such forges [in flight: change 28456].
- **Not yet:** 5, *In force wherever it is on*, and 6, *On every forge*:
  the sign-off holds only on forges where an owner has an account the
  root knows, judged at the start that takes kind 4, not on the
  playground's [in flight: change 28479].
- **Not yet:** 5.1, and 5.2's *No person owns the project*: no ask; a
  covered change waits for an approval on the forge alone [in flight:
  change 28459].
- **Not yet:** 5.2 and 5.3: no check of who takes or answers an ask, no
  sign-off in temper counted or kept, and no repair on an owner's words
  [in flight: change 28460].
- **Not yet:** 6: the change's row keeps no `owner_ask`, `owner_signed`
  or `owner_words`, and its `Repair` has no `owner` [in flight: change
  28455].
- **Not yet:** 7, *The ask*: no story of the ask across the root, the
  forge and jig [in flight: change 28461].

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
