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

## 2. Open questions

None.
