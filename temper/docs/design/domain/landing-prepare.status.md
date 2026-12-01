# landing-prepare: status

2026-12-01. Where the tree's code lags or departs from [landing-prepare.md](landing-prepare.md).

- **Not yet:** 1.3: the project's
  prepare and key commands, as jobs (`worker/jobs.md`).
- **Not yet:** 1.2 (*A conflict*) and 1.4: the prepare job running the repository's hooks on a conflicting member, committing what they settle by the member's way, leaving the rest with why, on one clock [in flight: change 29780]
- **Not yet:** 1.2 (*Its outcome*, *Lost or partial*) and 1.4: the landing keeping a settled member in its round with its settlement, a prefix taken without the job's report counting as settled, and their `clean` verdicts asked again [in flight: change 29782]
- **Design departs:** 1.2, from the request "A landing reads a member's
  trailers from its own checkout" of 2026-11-27, its first item, decided
  by its plan's design: the job writes the head's trailers into the
  squash it commits, where the request has it give them in its result.
  The squash is made in the job, before any result, and the job's
  result of 4,096 bytes could not hold five members' trailers of up to
  4,096 bytes each, while a larger result bound would keep the job off
  every worker of an earlier build, whose prepare the request keeps
  landing. Nothing of a person's changes: a squash keeps its head's
  trailers, and no list of commits is read for them.
