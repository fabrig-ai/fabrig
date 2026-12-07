# landing

Kind: concept

A landing is how a project that lands by turn lands a change: its candidate is proved by each gate's receipt, then its main is fast-forwarded to it.

## What it is

- **A project lands by queue or by turn.** By queue, the default,
  each change is checked by CI on its pull request and merged in its
  landing branch's queue. By turn, a change lands through a landing,
  and this page is that way.
- **A landing** is a task of the project's, made when a change of a
  project that lands by turn becomes ready, with that change and every
  change joined to it as its members. The deployment asks for it on the
  project's behalf, from the project's spend. Its changes wait on it.
- **Joined changes** are changes into different repositories of one
  project, one given a dependency on the other by an amendment
  (`task amend TASK --dependency TASK`), and every change joined to
  either. They land in one landing, upstream first. Two changes into one
  repository are not joined: the dependent lands in a later landing.
  A change made with its dependency waits for it, and lands after it.
- **A candidate** is what lands: the change's head when it holds its
  main's tip; otherwise the head the forge's rebase of the pull
  request onto main makes. The rebase rewrites the change's branch,
  and the pull request shows each candidate.
- **A gate** is one of a repository's test workflows, named in the
  repository's `.temper/ci.toml`, with the paths it ignores and whether
  it blocks. Its workflow runs only when temper dispatches it: it names
  `workflow_dispatch` alone among its triggers.
- **A key** is what a gate's result depends on: the candidate's files
  without the paths the gate ignores, and the gate's definition. Two
  candidates whose files differ only in ignored paths have one key.
- **A receipt** is a gate's result under a key: passed or failed, with
  its run. Receipts are kept per project, and a key that has one never
  runs again.
- **The turn** is the project's: one landing at a time holds it, for
  the seconds its merge takes.

## How it changes

A landing goes through these phases, each shown by `landing show`:

- **waiting:** a member is not ready: it is being produced or
  repaired, or a conflict is being resolved.
- **preparing:** its candidate is being made: main's tip is read
  afresh, and the change asks the forge for the rebase when its head
  lacks it.
- **proving:** each gate's key is computed from the forge's trees. A
  key with a receipt passes or fails at once. A key with none
  dispatches the gate's workflow on the change's branch, with the
  inputs `temper_commit` and `temper_key`, and its run, followed to its
  end, makes the receipt.
- **proved:** every blocking gate passed at each member's candidate;
  it waits for the turn. The first proved takes it first, but a landing
  whose member depends on a change in another live landing takes no
  turn until that one has landed.
- **in its turn:** the members merge one at a time, upstream first.
  Each member's main is read afresh: if it moved since its candidate
  was prepared, the landing prepares again for the members not yet
  merged, those merged staying landed; otherwise temper merges its pull
  request fast-forward only, at exactly its candidate, and reads it
  back before the next.
- **landed:** each member's main holds its candidate, and every change
  is landed.
- **held:** a gate's runs failed on their runner past the project's
  retries. It waits for a person.

A gate that fails in its workflow's own steps makes a failed receipt:
its change is repaired with the failing step's output, its new head
makes the change ready again, and the landing prepares again.

## What temper guarantees

- main moves only to a candidate every blocking gate passed at: the
  commit main holds is the commit the gates ran at, never a merge made
  after them.
- One key runs once at a time: two landings reaching one key wait on
  one run.
- A receipt comes only from a run temper dispatched for that key at
  that candidate. A status or a run anyone else made is never one.
- A runner's fault is retried, never repaired: a job that failed in
  its set-up or completion step alone, a run cancelled by no one of
  temper's, a run never found.
- Each gate shows on the candidate as the commit status
  `temper/gate/NAME`: pending with its key's first 16 hexadecimal
  digits once dispatched, then success or failure with its run as the
  link. A fast-forward makes main's commit the candidate, so main shows
  the statuses that proved it.

## Acting on it

- `landing show` reads a landing: each member's change, its candidate on
  its base, each gate's key with its receipt or run, and the turn.
  A live landing says `waits for:` what its step needs: for example,
  `the round's pull request to close`, or `nothing; it steps next`.
  Ended landings show no wait. JSON adds `waits`, null once ended,
  otherwise its `for` word and the `change`, `gate`, `run` and `landing`
  it names (null where unused).
  `landing list` lists live landings first, then newest first. Its
  heading gives the turn holder and how long it has held the turn,
  or `turn: free`. Each live line gives its step and last event's age,
  or `last event unknown` for an older row. Ended lines stay unchanged.
  Ages use the engine's document time, not ctl's clock: `2d 3h`,
  `4h 31m`, `37m 12s`, `12s`; a future time reads `0s`.
  List JSON adds `now`, `turn_since`, and each landing's `step` and
  `last_event`; times are nanoseconds or null where unknown, and an
  ended landing's step is null.
- `change show` reads the change's own way: its pull request and gates.
- A held landing is released or cancelled by the project's
  maintainers, as any held task is.
- On the forge, read the runs, logs and pull requests at the links ctl
  prints. What temper owns there changes only through temper.

## Limits

For the configuration members that need a restart, read `temper help configuration`.

- A project lands by turn on Forgejo alone: GitHub cannot merge fast
  forward only, and a start whose configuration asks for the turn for
  a project with a repository on GitHub is refused, naming it.
- A landing has at most one member per repository, and at most the
  deployment's bound of members. Changes join it by a dependency given
  by an amendment alone; a change's `with` and a project's pins do not
  join changes yet.
- How a project lands, and each repository's gates, are set in the
  configuration document's `landing` member, read at the start.
- A gate's name is at most 32 bytes, a word a branch name could hold;
  its workflow's file name at most 255 bytes; its ignored paths each a
  path prefix of whole segments (`docs`, `crates/x/README.md`), never a
  pattern.
- The deployment's limits bound the live landings, the gates of a
  repository, the ignored paths of a gate and the receipts a gate
  keeps. A change whose landing would pass one waits, ready, until there is
  room.
- A runner's faults are retried twice per key, then the landing is
  held.
- A gate keeps its newest receipts, and always the receipt of its
  main's tip.
