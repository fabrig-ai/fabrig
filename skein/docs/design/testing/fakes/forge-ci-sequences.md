# Commit checks in sequence

## 1. Order and pace

A repository's [commit checks](forge.md) normally run in parallel. A sequence
uses the declared context order and can override the inherited delay for each
job, including with zero. Its inclusive ranges are ordered and at most 60
seconds. All statuses become pending at the start; only the first job starts.
Each other job needs its predecessor and is blocked, with no steps, until that
job ends (passed, failed or skipped). It then starts and draws its delay from
the seed. The explicit `wait` and `run` phases of a declaration still apply.
A silent job never ends and never starts its successor. A sequence does not
combine with the automatic rerun chance.

Cancellation settles both the active job and its blocked successors. Pull
rebinding starts a new sequence on the same commit, replacing the old run and
its timers. Dependencies, pending timers and ranges survive an image; images
without sequence settings keep parallel checks.

Each job is still its own context. A lint, unit, end-to-end sequence can give
only the end-to-end job the declaration `.ci/e2e`: absent means passed and
`fail` in the head makes that job red, without changing lint or unit.

A sequence may also choose the pace for a particular head without changing
its verdict or adding a timing file to the tree. In declaration order, the
first pace rule whose file differs from the head's first parent sets the
range for all jobs of that head, overriding their inherited or individual
ranges. A merge head compares with its last parent instead, the side
merged in: a branch brought up to date with its target is paced by what
the branch carries, not by what the target gained since. An absent file
differs from a present one; an unchanged file, or one on a root commit,
matches no rule. This also applies to a staged or
squashed head by its own tree and parent, not by the branch name. Up to 16
rules, each with a distinct path, use the same range bound as a job's own
pace. Rules are kept with the checks across restart.

## 2. Open questions

None.
