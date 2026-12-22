# The checkout

## Purpose

The worker's workspaces: git checkouts on the worker's disk, prepared
from an assignment's items, held for one run or job, and the only place
the worker writes the forge from. It serves the worker's root, for every
run, merge, close and landing job, and the engine, which reads what each
push and save left on the forge. Part of [the worker](../README.md).

## Ideas

- **A cache keyed by workstream.** The runs of one piece of work share a
  key and find their repositories cloned. A cached checkout is reused
  only if it holds exactly the repositories named, and is reset to the
  start: nothing local is authoritative. A fixed number of workspaces;
  a new workstream takes the least recently used idle one.
- **One blob-less store per repository,** keyed by its remote's digest,
  outside every workspace, bringing commits and trees; every checkout
  borrows its objects and fetches only the file contents it checks out.
  Stores outlive a restart, so a new workspace fetches only what the
  worker lacks.
- **Two git directories.** The worker's own, outside the work tree,
  named on every operation of the worker's git; the run's `.git`, the
  run's to write, its objects borrowed, given a view of the worker's
  HEAD, index, merge and pins. Nothing a run writes in its `.git`
  reaches the worker's git.
- **A hold** runs one operation at a time (a prepare, a push or a save),
  each a sequence of git operations with deadlines as data. Prepares
  take a permit, a few at once, queued in order of arrival; pushes and
  saves never wait behind them.
- **Prepare checks out exactly the start:** a branch, a commit, saved
  work, a base with heads merged in (each merge committed), or a merge in
  progress left with its conflicts for the run. `refs/temper/landing`
  pins, frozen for the hold, the landing tip, the head a delivery
  replaces or a named pin, so the project's checks take one base. A
  goal's reds and main's counts are written for the run's checks.
- **Push commits what the run checked:** exactly the work tree, on the
  worker's HEAD and merge, keeping a committed merge's ancestry and a
  local commit unchanged, as a fast-forward, admitted first, leased on an
  expected head where one is named. A second parent the remote can't
  reach is refused, but for a landed dependency's head, which the hold
  catches up with once.
- **A save pushes unchecked** to the task's saved-work branch, refusing
  conflict markers; the next attempt starts from it, the tree following
  the transcript.
- **A base per repository** whose landing head holds a `warm` hook: a
  work tree with what the hook built, brought to each new head by a warm
  job and put in place whole. A run's or a close job's repository is
  copied from it, by clone where the disk can, by bytes where it can't,
  so a build recompiles only what its start changed.
- **A workspace kept for its run:** a drain's or crash's workspace is
  marked and kept across a restart for that run's next attempt, saved
  first at its take-up.

## Invariants

- No credential on disk: every operation that reaches the forge or
  commits names an identity the protocol layer maps for that invocation.
- A push is never forced and never cancelled; one ending ambiguously is
  verified against the forge.
- Each repository lands on its own; a run is told done only if every
  changed one landed.
- A store or a base is never made again for a fault; a checkout that
  broken git may have damaged is made again from empty.
- A copy never reads a base half moved: a move waits for copies in
  flight, and a copy waits for a move.
- A failed copy makes its repository from nothing, told; never a silent
  byte copy.
- A failed prepare answers with a bounded detail naming the workspace,
  repository, step, git command and times.

## Edges

- **The worker's root** asks prepares, pushes and saves, and asks the
  engine for what the checkout needs (whether a dependency landed, a
  goal's reds). It passes Git remotes and optional programs, not forge
  references.
- **[The checkout's git](../../../protocol/git/README.md)** runs each
  operation; its marks, stores and bases are that component's files.
- **The forge** through git alone. A writable repository's missing base
  branch is made from its default branch; other branches temper needs
  before a push are the engine's.
- **The engine** sends warm jobs at each landing branch's move and reads
  the bases each hello names.

## Decisions

- Stores blob-less: a clone in seconds; each checkout fetches its own
  file contents.
- Two git directories rather than one: a run can't plant a hook,
  filter or reference the worker's git would follow.
- A fresh copy of the base per hold, not a reused workspace: nothing a
  run wrote crosses workstreams; the workspace-reuse variable is gone.
- Never `--reflink=auto`: a fault would cost a byte copy unseen.
- A base lives within its store's slot, given up only to a worker
  serving more repositories than its slots: no bound of its own.
- The warm hook runs unconfined, with the network and no forge
  credential: it is landed code.
- A save is no task's own delivery: its tree ran no check.
- Pack counts, due at 25, keep stores and git directories packed; git
  runs no maintenance of its own.

## In the code

- `temper-worker-domain-checkout`: `Domain` and `step`, the cache
  (`Store`, `Workspace`), `Hold` and its prepare steps, `bases`,
  `combine`, `documents`, `files`, `write`, and `git::Op`.
- `temper-worker-protocol-git`: the operations' io, the kept marks
  (`files/kept`) and copies (`base`).
- Worlds: `temper/tests/worker/checkout` (`fakes` on fake git and disk,
  `suite` on real git against an owned Forgejo).

## Contracts

None: the marks, stores and bases on disk are the worker's own, read by
its next start and set aside by a build that doesn't know them.

## Open questions

- Indexing a checkout for a code graph while preparing it.
- Queued prepares by kind rather than arrival; a workspace's
  repositories in parallel.
- A store's upkeep, a store damaged past its references, and two remotes
  of one token.
- A store keeping the contents its checkouts fetched.
- A goal's saved start overtaken by its change's repair.
- A park with markers left, and a copy's tip that is a merge.
- A push's message through a squash; an assignment naming an expected
  head for every start.
- An earlier merged head lost: only HEAD's second parent is checked.
- The delivery's second-parent fetch asking for every branch and tag.
- Unbuilt work and the questions awaiting the user: the worker's
  [`unbuilt.md`](../unbuilt.md).
