# Jobs

Jobs are jig's (jig's `domain/hosts/hub.md`, 9). The worker's root
composes a job capability, `temper-worker-domain-tooling`, beside
smith's agent processes, and declares in its hello the kinds it runs:

| Kind | What it runs | Its spec | Its result |
|---|---|---|---|
| 1, prepare | a landing's stack for one repository (`../landing-prepare.md`, 1.2 and 1.3): temper's own merge train, or the project's prepare command | the repository, the round's base and the commit it stacks from, the train's `combine` and its upstream's tip, its members' heads in order with their messages, branches and own `combine`, the upstream candidates and the pins between them, the command and the home's revision | how each member was combined, merged or squashed, and each conflict's member, kind and files; each gate's key, when the project's key command is named |
| 2, key | a gate's key at a candidate, by the project's key command (`../landing-proof.md`, 1.1) | the repository, the candidate, the gate, the command and the home's revision | the key |
| 3, merge | a merge of a base into a head, the conflicts the project's merge command knows settled (`../forge/change/repairs.md`) | the command, the head and the base | the files settled, and a record of each left, its kind and, for a deletion or a rename, the side and the commit that made it (`../../protocol/tooling.md`, 4.1), carried as bytes and parsed by no reader |
| 4, close | what a goal leaves in its branch settled by the project's close command, before its landing (`../forge/branches-closer.md`, 1) | the command, the close request and whether it asks for a typed refusal and for an outdated finding | the files settled, or the close check's refusal or outdated finding (`../../protocol/tooling.md`, 4.2) |
| 5, finish | an accepted offer's commit checked by the tree's finish hook, and pushed (`../copies/offers.md`, 4) | whether to run the hook and whether to push | passed, refused, changed or stale |
| 6, head | a prepared landing's head: its source's tip with `.goal/` as the base holds it (`../forge/goal-plan.md`, 4) | the goal, the source's tip and the base's tip | none |
| 7, write | a change written from a batch of ways: the batch's files laid over its landing branch's tip (`../forge/change/written.md`, 5) | the commit's message and the files, each a path and its text | none |
| 8, publish ways | the batch's files over the pinned home landing tip, created at one new branch outside the managed prefix (`../forge/change/written.md`, 4) | the write request of kind 7; the scoped workspace names the pinned base and the absent target | the commit published, or a definite name collision; an uncertain write is reconciled, not retried as a collision |
| 9, trial | a flake's trials: the repository's `trial` hook run once per trial at a pinned commit, a fresh process each (`../finding-proofs.md`, 11) | the repository, the pinned commit, the finding and its claim's number, the flake's source and ids, and the trials still to run | the trials passed, the CPU they spent in milliseconds, and how it ended: the trials all passed, a trial failed (its number and log), a trial couldn't run here (its words), or the job's time ran short |
| 10, land | a change's landing with no pull request (`../forge/change/direct.md`, 3 and 4): a member combined onto its landing branch's tip as temper's merge train combines one (`../landing-prepare.md`, 1.2), or a landing's proved prefix taken as it is, pushed to the landing branch as a fast-forward, leased on that tip | the repository, the landing branch and its expected tip, and either the member (its change, head, messages and `combine`, whether to take its head's trailers, and the branch's upstream's tip) or the commit to push | landed, with the commit pushed; a conflict, with its files; or stale, the branch not at the tip given |
| 11, warm | a repository's base brought to its landing branch's head by the head's `warm` hook (`bases.md`) | the repository, its landing branch and the head | the head warmed, or that the head holds no hook |

## 1. Job declarations, commands and delivery

- **Its kinds are entries** the root gives the capability: each a
  kind's number, the command's verb (its second argument,
  `../../protocol/tooling.md`, section 2) and whether it delivers. The hello
  declares each with the worker's limits for jobs: its spec's and
  result's bytes and its longest deadline. Prepare and key are the first
  two, by the table, merge the third, close the fourth, finish the
  fifth, head the sixth and write the seventh, publish ways the eighth,
  trial the ninth, land the tenth, warm the eleventh; a worker
  declares a kind only once it is built, and none before. A kind's
  meaning to a worker is fixed by its number: a change of it is a new
  kind, so a job is never placed on a worker of a build that reads it
  otherwise (`../../protocol/wires.md`, section 8).
- **One spec and one result for every kind:** the spec, temper's record
  in its payload codec, the command's path in the job's directory and
  the request file's bytes, the path under `home/` for a command of the
  project's home (prepare and key) and under the repository's own name
  for one of the repository it merges or closes (merge, close); the
  result, the result file's bytes as the
  command wrote them. Exit 0 and 3 finish the job with that result
  (`../../protocol/tooling.md`, section 1); any other exit fails it as its
  own, with the end of its error output as detail; a result file missing
  or past its bound fails it too. The engine's procedure that made the
  job reads the result.
- **In the checkout,** prepared from the job's items as a run's
  workspace is (`checkouts.md`): the repository at its main's tip, each
  member's head fetched beside it, each upstream at its candidate, and
  the project's home at the pinned revision, read-only.
- **Its items go with every offer.** The engine works the items out at
  the job's claim and keeps them, by task and attempt, until that
  attempt answers or its assignment is dropped, as jig's link keeps the
  job itself. A worker that answers busy has the same attempt offered
  again (jig's `domain/engine/executors.md`, 5), and that offer carries
  the same items (2026-11-25: one that found none aborted the
  engine).
- **A command is a process** of the protocol layer's, its argument list
  the contract's (`../../protocol/tooling.md`), its directory the job's,
  its environment free of credentials and of the worker's own, its
  wall time the job's deadline, its output files bounded; it reaches no
  forge, since the checkout fetched everything it reads: the files it
  checks out and merges, and for a merge left in conflict, the contents a
  rename-detecting comparison of each side's history reads
  (`../../protocol/git-operations.md`, 1.6). A read past those, of a file
  no step fetched, fails as git does, naming the object. The worker kills
  its group at that deadline, at the job's cancel, or as the worker
  aborts, and the kill names which: `Deadline`, `Cancelled` or `Closed`
  (skein's `runtime/io/processes.md`, section 5). What it prints, stdout
  and stderr, is the job's output, numbered, labelled, bounded and told
  up the link before the job goes (`output.md`).
- **Then the delivery:** a prepare job's prefixes are pushed, each to
  its member's branch in the landing, the branches the items name as
  writable, expecting each new (`../../protocol/git-operations.md`, 1.4,
  `Create`); a branch already there fails the job as undelivered, and
  the landing reads its branches (`../landing-prepare.md`, 1.2). A key job delivers nothing. A delivering
  kind other than prepare delivers, on exit 0, the head of the repository
  its items name as writable, as a fast-forward onto that branch through
  the checkout's push (`checkouts.md`), as a run's delivery is; a push refused
  fails the job as undelivered.
- **The land job, kind 10** (`../forge/change/direct.md`, 3 and 4), runs
  no tooling command and no hook: its checkout is the repository at the
  expected tip, the member's head fetched beside it, and the upstream's
  tip where given. It combines the member as the prepare job combines
  one onto the prefix below (`../landing-prepare.md`, 1.2: its `combine`,
  its head's trailers, merged where it brings its upstream's commits),
  or takes the commit it is given, which must hold the tip; then pushes
  that commit to the landing branch its items name as writable, as a
  fast-forward leased on the tip and admitted first
  (`checkouts-push.md`, 1). A merge that leaves a conflict is answered
  `conflict` with its files, nothing pushed; a branch found at another
  tip, before or at the push, `stale`. Any other failure fails the job as
  its own.
- **The finish job, kind 5** (`../copies/offers.md`, 4), runs no tooling
  command: its checkout is the offer's commit exactly, `refs/temper/landing`
  pinned at the offer's base; where its request asks, it runs the tree's
  `.temper/hooks/finish` as smith runs a check (smith's
  `domain/run-delivery.md`, 1.1), bounded by the tree's hook timeout
  within the hooks' ceiling, the deployment's `forge.hook_timeout_max_ms`; a run that leaves a tracked file changed
  is refused, naming the files; and where its request asks, on a pass,
  it pushes the commit to the branch its items name as writable under
  the lease of their expected head. The worker writes its answer itself:
  passed, with the pushed commit where it pushed; refused, with the
  output's tail; changed; or stale, the branch not at the expected head.

## 2. Limits and command requests

- **The worker's limits** bound a job's spec, its result and its output
  files, and a job beyond them is refused as invalid. The worker's places
  set the `jobs` bound: a start past it returns `StartRefused` with `jobs bound`.
  Each admitted job has at most one process or one hook check at a time.
- **The merge kind,** kind 3, verb `merge`, delivering, is built first
  (`../../protocol/tooling.md`, 4.1). Its checkout holds one repository,
  the change's, under its own name, writable, prepared as a resolution's is:
  the head checked out and the base merged in, not committed, the
  conflicts marked (`checkouts.md`), but that where the head holds
  `.temper/hooks/pre-merge`, the worker fetches the contents it reads,
  runs it between the head's check out and the merge, and merges the
  trees it gives (`../../protocol/tooling.md`, 4.3); its command is found in that
  checkout, the repository's `.temper/hooks/merge`, and one without it
  has none (`../../protocol/hooks.md`, 4.2, 4.3 and 5), so the spec's
  command is the repository's name, `/`, then `.temper/hooks/merge`,
  the kind having the worker find it, no field of the spec asking
  (`../../protocol/wires.md`, 8). On exit 0 the delivery commits
  the tree as the merge, both parents, and pushes it as a fast-forward
  onto the branch the item names as writable, a resolution's push; a
  file still unmerged or marked refuses it, and the job fails as
  undelivered. On exit 3 nothing is delivered, nor where the checkout
  holds no command and the merge is in conflict, the job finishing with
  none's result (`../../protocol/hooks.md`, 4.2); a clean merge with no
  command is delivered as on exit 0. The engine learns which
  from the branch, not the result: its head moved, or not (`../forge/change/repairs.md`
  ). Its bounds, the engine's declaration and the worker's alike:
  a spec of 4,096 bytes and a result of 512, within jig's
  `tasks.spec_bytes` and `tasks.result_bytes` in the small profile,
  which the core holds every declared kind to, and a deadline of 86,400
  seconds, the hooks' ceiling's greatest, the small profile's constants;
  each job's deadline is the hooks' ceiling, the deployment's
  `forge.hook_timeout_max_ms` in whole seconds, rounded up, and
  its command's time the hook's (`../../protocol/hooks.md`, 2.3). The engine declares the kind
  only where its tasks limits hold those bounds; a deployment that
  configures them smaller declares no kind 3 and makes no merge job.
- **The close kind,** kind 4, verb `close`, delivering
  (`../../protocol/tooling.md`, 4.2). Its checkout holds one repository,
  the close change's, under its own name, writable, prepared as a
  producer's is: its own branch made at the goal's branch's tip, the
  commit its change read as it made the job, fetched by that commit
  (`../forge/change/repairs-releases.md`, 1), and
  checked out, clean (`checkouts.md`), copied from its base where it has
  one, as a run's is (`checkouts-prepare.md`, 1.1); its command is found in that
  checkout, as the merge kind's is: the repository's `.temper/hooks/close`,
  and one without it has none (`../../protocol/hooks.md`, 4.2, 4.3 and
  5), so the spec's command is the repository's name, `/`, then
  `.temper/hooks/close`, found by the kind, as the merge kind's is, and
  its request the close request's bytes, which the engine writes whole. Its spec asks for a
  typed refusal, `JobSpec`'s `refusal` true, and for an outdated
  finding, its `outdated` true (`../../protocol/wires.md`, 8). When
  asked for a refusal the worker sets `TEMPER_CLOSE_REFUSAL=3` and
  `TEMPER_CLOSE_RESULT_BYTES` in the command's environment
  (`../../protocol/tooling.md`, 2). The latter is the lesser of the
  spec's result limit (512 when absent) and the worker's declared close
  result bound. When asked for an outdated finding, it sets
  `TEMPER_CLOSE_OUTDATED=3`. On exit 3 it delivers nothing and
  finishes the job with the result, as for a merge, and the engine reads
  it. On exit 0 the delivery
  commits the tree as the command left it, one parent, the tip, its message
  `Settle goal G's status`, G the request's goal, and pushes it as a
  fast-forward onto the branch the item names as writable, a producer's
  push; with nothing staged it commits and pushes nothing, and the job
  is done, as where its checkout holds no command, the job finishing
  with none's result. The engine learns which from the branch, as for a merge: its
  head moved, or not. Both declare a spec of 16,384 bytes and a deadline
  of 86,400 seconds; each job's deadline is the hooks' ceiling, as for
  kind 3. The engine declares 512 result bytes for placement, the least a
  worker must take, and contracts the close job at 8,192. The worker
  declares 8,192 result bytes. The engine declares close only when its
  tasks limits hold the spec and the 8,192-byte contract. The requester
  decided on 2026-11-27 to give the goal more of the failures at once and
  keep workers that declare 512 eligible on result size.
- **A hook is found and checked before it runs** (`../../protocol/hooks.md`,
  2.2, 2.3 and 4.3): at a merge or close job, by its kind, the worker
  looks for the repository's
  `.temper/hooks/` and the kind's hook in the job's checkout, without
  following a link, and runs the hook or nothing, answering none; a
  merge or close spec naming another command is refused at its start.
  A command whose path in its repository starts `.temper/hooks/` runs
  only where the checkout holds it as an executable regular file, or as
  a symbolic link whose target is a bare name naming one beside it,
  checked by skein's sibling open. Anything else at a hook's path, or
  nothing there at a job of another kind, ends the job as the command's
  failure, spawning nothing, its
  tail one line naming the hook and why, as
  ``hook `.temper/hooks/close`: not executable``; so does a fault of the
  hooks' `config.toml`. A hook runs within its time, the `config.toml`'s
  or ten minutes, cut at the ceiling, and one past it is killed and
  fails as the command's failure. Any other command runs as before.
- **The prepare kind,** kind 1, verb `prepare`, delivering, built as
  temper's own merge train for a round's stack (`../landing-prepare.md`, 1.2),
  the project's prepare command not yet. Its spec's
  command is empty, which names temper's own: the job runs no process
  but the repository's hooks on a member whose merge conflicts (below).
  Its request is `../../protocol/tooling.md`, 4's, read by the worker. Its
  checkout holds one repository, the train's, under its own name,
  writable to the prepare's branches alone, prepared as a base with
  heads merged in (`checkouts.md`) but from the request's `from` by its
  commit, not a branch's tip: that commit checked out, and each
  member's head, in the request's order, fetched by its commit and
  merged with no fast-forward onto the prefix below
  (`../../protocol/git-operations.md`, 1.6), a head the prefix contains still a
  merge, and, where the request names the train's upstream, its tip
  fetched by its commit beside them. Each merge is committed at once
  (`../../protocol/git-operations.md`, 1.7) by the member's own `combine`
  where the request gives one, else by the request's `combine`, the
  repository's identity as its author, and is the prefix the next
  member is merged onto:
  - **`merge`,** or **`squash` for a member that brings its upstream's
    commits** (`../landing-prepare.md`, 1.2), which `Brings` (`../../protocol/git-operations.md`,
    1.9) tells of the head, the request's `main` and the upstream's tip:
    two parents, the prefix below and the head, and the member's
    `message` from the request as its message;
  - **`squash`** otherwise: the same tree, one parent, the prefix
    below, and the member's `squash` message, committed even when the
    tree is the one below's (`always`). For a member the request marks
    `head_trailers`, the job first reads its fetched head's message
    (`Message`, `../../protocol/git-operations.md`, 1.9) and commits
    `squash` with that message's TRAILERS (`../../protocol/tooling.md`,
    4); a member it merges reads none.

  A head that does not merge cleanly is no failure, whatever `combine`
  says. The merge is abandoned, and the job first merges that head
  onto `main`, the round's base, from a clean checkout of it, to tell
  the conflict apart: `"with": "branch"` when that merge conflicts too,
  its files that merge's, and `"with": "member"` when it is clean, its
  files the stack's; a member whose prefix below is `main` itself is
  `"branch"` with no second merge. That merge runs no hook, and its
  kind and files are the conflict's, whatever the hooks do next. Then,
  where the request asks for the hooks (`hooks`), the job settles the
  member as `../landing-prepare.md`, 1.4 says, one hook at a time and
  each only where the clock allows (below):
  1. **`pre-merge`:** the member's head checked out, clean. Where it
     holds `.temper/hooks/pre-merge`, found, checked and timed as at a
     merge job (`../../protocol/hooks.md`, 2.2, 2.3 and 4.3), the
     worker fetches the contents of the prefix below's tree and of
     their merge bases' trees (`../../protocol/git-operations.md`,
     1.15), runs it, and merges the trees it gives in step 2. A hook
     that gives none, fails or runs past its time gives nothing, as at
     a merge job (`../../protocol/tooling.md`, 4.3), and the head is
     checked out again, clean. A failure of the fetch is the job's, as
     a failed fetch of a head is.
  2. **The merge:** the prefix below merged into the head, not
     committed (`../../protocol/git-operations.md`, 1.6), HEAD the
     member's head and MERGE_HEAD the prefix below. With nothing in
     conflict, the member is settled.
  3. **`merge`:** otherwise `.temper/hooks/merge`, found in the merge
     in progress, checked and timed as at a merge job
     (`../../protocol/hooks.md`, 2.2, 2.3 and 4.3), runs. Exit 0 with no
     file unmerged and none still marked settles the member.
  4. **Settled:** the tree the hooks staged in the index, nothing else
     of the work tree, is committed as the member's prefix by its way
     (above): under `merge`, two parents, the prefix below first and
     the head second; under `squash`, the prefix below alone. It is
     the prefix the next member is merged onto, and it is reused or
     pushed as any member's is. **Left:** otherwise the merge is
     abandoned, the prefix below checked out again, clean, and the
     member skipped with the conflict and why the hooks left it.

  Each hook runs in the job's directory, laid out as a merge job's,
  with its arguments, environment and `PATH`
  (`../../protocol/tooling.md`, 2 and 3), and the merge's request,
  `{"version":1,"head":"HEAD","base":"PREFIX"}`, HEAD the member's head
  and PREFIX the prefix below, written before it runs. `request.json`
  and any `result.json` are removed once the hook has ended. The job
  reads `pre-merge`'s result as a merge job does, and no result of
  `merge`'s: its exit code and the index decide. Why a member is left,
  its conflict's `left` (`../../protocol/tooling.md`, 4):
  - `left`: `merge` exited 3;
  - `none`: the merge in progress holds no `.temper/hooks/merge`
    (`../../protocol/hooks.md`, 4.2);
  - `failed`: the hook refused by `../../protocol/hooks.md`, 2.2, a
    fault of its `config.toml`, the hook left in conflict, any other
    exit or a signal, or exit 0 leaving a file unmerged or marked;
  - `time`: `merge` ran past its time and was killed with its group;
  - `deadline`: the clock had no room for `pre-merge` or `merge`.

  **One clock per attempt:** before each hook the job reads what is
  left of its deadline, counted from the attempt's start, and runs the
  hook only where that covers the hook's time, its `config.toml`'s or
  ten minutes, cut at the ceiling the items carry
  (`../../protocol/hooks.md`, 2.3), and a margin for what is still to
  come: 60 seconds, and 60 more for each member of the request from
  this one to the last, for its commit, the stacking above it and the
  pushes. Otherwise the member is left, `deadline`, and every member
  of the attempt that conflicts after it is left so too, with no hook
  run. The worker's log line for the job names each hook it ran
  or did not run, its time and any cut, and `pre-merge`'s TEXT
  (`../../protocol/tooling.md`, 4.3), which the prepare's result does
  not carry. A request without `hooks`
  runs none, and its conflicts carry no `left`.

  Once every member is merged or skipped, the job
  ends with exit 0's result where at least one member combined,
  `{"combined": [{"member": N, "by": "merge" | "squash", "settled":
  {"with": "branch" | "member", "count": N, "files": [PATH], "cut":
  BOOL}}], "conflicts": [{"member": N, "with": "branch" | "member",
  "files": [PATH], "cut": BOOL, "left": REASON}]}`, `settled` present
  only for a member the hooks settled, `left` only where the request
  asked for the hooks, and `conflicts` left out when none
  (`../../protocol/tooling.md`, 4); it delivers each combined
  member's prefix to its branch, in the request's order (above); and
  with exit 3's, `{"conflicts": [...]}`, where none combined, pushing
  nothing. The files are as the merge names them, each list, a
  settlement's among them, cut so that the result fits its bound and
  marked `"cut": true` when cut. A push
  that finds its branch already at the reused prefix verifies it by
  fetching and counts it as delivered. An existing branch that fails the
  whole-tree and ancestry checks of `../landing-prepare.md`, 1.2 is undelivered,
  with any earlier pushes kept. Its repository's item is writable by a form of its
  own, at the end of the worker wire's `Access`: `Prefixes`, the
  branches it may create or reuse from an earlier delivery of the same
  round (`../landing-prepare.md`, 1.2), one per member of the request in its order,
  and no other; each member's `prefix` in the request must be its
  branch there, and a request whose branches differ in number or name
  is refused as invalid. The engine's workspace for the job grants a
  push on each of those branches, each held by the landing. Its bounds:
  a spec of 16,384 bytes and a result of 4,096, the small profile's
  constants, and a deadline of 86,400 seconds, the hooks' ceiling's
  greatest, as kind 3's, in the engine's declaration and the worker's
  alike. Each job's deadline is the longer of 10 minutes and the hooks'
  ceiling, as kind 3's, and the engine's declaration of it and
  the workers it places it on are
  `../../protocol/wires.md`, 8's. The engine declares the kind only
  where its tasks limits hold those bounds, as kind 3's. The engine
  learns the prefixes from the branches, read afresh, and the
  conflicts and settlements from the result
  (`../landing-prepare.md`, 1.2 and 1.4).
- **The head kind,** kind 6, verb `head`, delivering, temper's own: its
  spec's command is empty and the job runs no process. Its request is
  `{"version": 1, "goal": G, "source": "HEX", "base": "HEX"}`, G the
  goal's task number and the two commits in 40 or 64 lowercase
  hexadecimal digits, which the worker reads; a request of another form
  is refused as invalid. Its checkout holds one repository, the
  prepared landing's, under its own name, writable to the change's own
  branch alone, at the tip the item expects, with the source and the
  base fetched by their commits beside it. It sets the tree, merging
  nothing: the source's tree, with the root's `.goal` entry replaced by
  the base's, or removed where the base's root holds none. Where the tip
  is not the source, already holds that tree and contains the source,
  it delivers nothing and the job is done. Otherwise it commits that
  tree, even where the tip is the source and its tree that tree, so the
  first head is always a commit whose parent is the source, the repository's
  identity its author, its message `Prepare goal G's landing at S`, S
  the source's first 12 hexadecimal digits, its parents the tip and the
  source, or the source alone where the tip is the source, and pushes
  it as a fast-forward onto the branch, a producer's push. Its result is
  empty; the engine learns its head from the branch, read afresh
  (`../forge/goal-plan.md`, 4). Its bounds, the engine's declaration and
  the worker's alike: a spec of 4,096 bytes, a result of 512 and a
  deadline of 10 minutes, the small profile's constants; the engine
  declares it only where its tasks limits hold those bounds, as kind 3's.
- **The write kind,** kind 7, verb `write`, delivering, temper's own: its
  spec's command is empty and the job runs no process. Its request is
  the worker wire's `WriteRequest`, encoded as a versioned record:
  `message`, at most 256 bytes, and `files`, at most 64, each a
  `WriteFile`, `path` at most 256 bytes and `text` at most 65,536. A
  request that doesn't decode, holds no file, names a path twice, or
  names one other than `.temper/ways.toml`, `.temper/ways/NAME.toml` or
  `.temper/charters/NAME.md`, NAME holding no `/`, is refused as invalid.
  Its checkout holds one repository, the change's, under its own name,
  writable to the change's own branch alone, at the tip the item expects,
  the landing branch's tip the change made its branch at. It lays the
  files over that tip's tree, each a regular file at its path, its
  directories made where the tree lacks them, every other entry as the
  tip holds it; a path whose directory the tip holds as a file fails the
  job, naming it. Where that tree is the tip's, it delivers nothing and
  the job is done. Otherwise it commits it, the repository's identity its
  author, its message the request's `message`, its one parent the tip,
  and pushes it as a fast-forward onto the branch, a producer's push.
  Its result is empty; the engine learns its head from the branch, read
  afresh (`../forge/change/written.md`, 5). Its bounds, the engine's
  declaration and the worker's alike: a spec of 131,072 bytes, jig's
  standard bound on a task's spec, so that a batch of ways and their
  charters fits, a result of 512 and a deadline of 10 minutes, as the
  head kind's; the engine declares it only where its tasks limits hold
  those bounds, as kind 3's.
- **The trial kind,** kind 9, verb `trial`, not delivering, temper's own:
  a flake's trials (`../finding-proofs.md`, 11). Its request is the
  worker wire's `TrialRequest`: the finding (project and number) and its
  claim's number, the source (at most 64 bytes), the ids (at most 64, of
  at most 512 bytes), and `trials`, those still to run. Its checkout
  holds the repository alone, read-only, at the pinned commit, fetched
  as a run's base is. The worker finds the `trial` hook as `close`'s is
  found (`../../protocol/hooks.md`, 2.2 and 4.2) and runs it once per
  trial, `.temper/hooks/trial SOURCE ID...`, a fresh process each, with
  no credential, each within its time (`../../protocol/hooks.md`, 2.3),
  measuring each trial's CPU, user and system, as the process layer
  reports it for the finished child and the descendants it reaped
  (skein's `runtime/io/processes.md`, 1); a descendant left unreaped
  goes uncounted, the project's own tooling holding its budget
  (`../finding-proofs.md`, 11). It stops at the
  first trial that doesn't pass, at `trials` passed, or where the job's
  deadline leaves less than one trial's time. Its result is the worker
  wire's `TrialResult`: `passed`, the trials passed, `cpu_ms`, and its
  end, `done`, `failed { trial, log }` (the trial's number from 1 in
  this job and its output's tail, at most 2,048 bytes), `unrun { words }`
  (exit 3, its output's last line, at most 512 bytes; or no hook, or a
  hook its check refuses, saying so) or `time`. A trial past its time is
  killed and failed, its log ending ``ran past its N s``. The job fails
  only where its checkout can't be made, which the engine reads as
  `unrun`. Its bounds: a spec of 65,536 bytes, a result of 4,096 and a
  deadline of the hooks' ceiling, the deployment's
  `forge.hook_timeout_max_ms` (`../landing-settings.md`, 1.1).
- **The warm kind,** kind 11, verb `warm`, not delivering, temper's own:
  a repository's base brought to its landing branch's head (`bases.md`).
  Its spec's command is empty. Its request is the worker wire's
  `WarmRequest`: the repository's name and its landing branch, each at
  most 1,024 bytes, and the head. Its items hold that one repository
  alone, by that name, read-only, its start the head as a commit, with no
  saved work, admission or copy, and neither documents nor files;
  anything else is refused as invalid, naming why, and so is a deadline
  past its bound. It holds no workspace of the cache: its item gives the
  base's update its remote, program, identity and account (`bases.md`,
  3.1), and the identity's credential reaches the update's fetches alone.
  - **Its run:** the checkout's update brings the base to the head's
    contents (`bases.md`, 3.2, steps 1 to 5), a head without the hook
    ending the job there. Otherwise the worker finds and checks
    `.temper/hooks/warm` in `warming/<token>/tree` and reads its time,
    the `[warm]` table's or the ceiling the items carry, as
    `../../protocol/hooks.md`, 2.2, 2.3 and 4.4 say. It runs the hook
    only where what is left of the job's deadline covers that time and
    600 seconds for the update's end, and runs it as
    `../../protocol/hooks.md`, 2.4 says: its argument list the hook's
    path, then `warm`; its directory the tree; its environment the
    agents' own (`../../protocol/configuration/worker.md`, section 1)
    with `HOME` and `TMPDIR` the base's `home/`, and nothing added, no
    credential and no token. Its output is the job's (`output.md`). The
    worker kills its group at its time, at the job's cancel or deadline,
    or as the worker aborts, and reaps it before the update goes on. Exit
    0: the checkout checks the tree, packs and puts the base in place
    (`bases.md`, 3.2, steps 7 to 9); any other end sets the update aside.
  - **Its result** is the worker wire's `WarmResult`: `warmed`, with the
    head, or `no_hook`. A hook refused, a fault of `config.toml`, a
    hook's exit other than 0 or its signal, its time, a deadline that
    leaves it no room, or tracked files the check finds changed fail the
    job as the command's failure, its tail naming the hook and why, as
    ``hook `.temper/hooks/warm`: ran past its 3600 s`` or ``hook
    `.temper/hooks/warm`: left tracked files changed: Cargo.lock``. A
    step of the update that fails, or an update the checkout refuses at
    its entrance, fails the job as a preparation that failed, naming the
    step (section 4). Either way the base stays at its previous head,
    save where the place itself fails: then the base is forgotten and
    set aside, and the next update makes one from nothing (`bases.md`,
    3.3). The job is tried again within its tries.
  - **Its bounds:** a spec of 4,096 bytes, a result of 512 and a
    deadline of the hooks' deadline limit, 86,400 seconds, plus 3,600
    for the update's own steps; an engine gives each warm job the
    project's ceiling plus those 3,600 seconds.

## 3. Writing the spec and bounding the request

- **The spec is written by the engine's root** as it makes the job, in
  the worker wire's `JobSpec` record, since jig takes a job's spec as
  the application's bytes when the job is made (jig's
  `domain/tasks/lifecycle.md`, 3.1) and only the root makes it: the one record
  of a protocol crate the root encodes, a pure function of the
  command's path and the request's two commits; a warm job's, of its
  `WarmRequest` alone, its command empty (section 2, kind 11). The domain reads no
  job's result: the change acts on its branch, read afresh, and carries
  the result's bytes as words.
- **A spec reaches the worker at the worker's layout:** jig's store
  converts a kept spec to the engine's layout as it reads it, and the
  engine converts what it sends to the worker's
  (`../../protocol/wires.md`, 8). So a spec that does not decode is
  malformed, never a layout's gap: the worker refuses the job naming
  `job spec`, whatever its kind, and no check that reads what the spec
  would have asked speaks for it (a prepare's items carrying prefixes
  are refused `job spec`, not `prefixes require temper prepare`); a
  finish job's spec keeps its own words, `finish job spec`. It is a
  start refused as invalid, a permanent failure, as before.

Before writing the request or starting the command, the job capability
refuses a command path that is absolute or contains a `..` segment. The path
resolves relative to the job's workspace root (2026-11-04). The worker's
places also bound simultaneous job file operations: when they fill, a write
answers `written: false` and a read answers `bytes: None`.

A merge job prepares whatever the count of the files in conflict. Past
the checkout's `conflicts`, every file stays marked in the tree and
unmerged in the index, and the checkout names the first `conflicts` of
them (`checkouts.md`; `../../protocol/git-operations.md`, 1.6). The command reads the
index, never that list, and stages each file it settles, in the run's own
git directory (`checkouts.md`, *Two git directories*); its delivery scans
every file the merge left in conflict, in pages past `conflicts`, and
refuses one still marked (`../../protocol/git-operations.md`, 1.7) (2026-11-09).

## 4. Failure lines

A job's failure is a line on the side that met it, and on the engine's
too (2026-11-09):

- **On the worker,** when its hub answers a job failed or refused, one
  line on its stderr: `<binary> worker: run RUN attempt ATTEMPT job KIND
  VERB failed CLASS: WHY`, or `refused REASON: WHY`. RUN and ATTEMPT are
  the assignment's, KIND and VERB the kind's entry, CLASS the job's
  failure as jig types it (`Unprepared(Transient)`, `Failed`,
  `Undelivered(Failed)` and the rest; jig's `domain/hosts/hub.md`, 9).
- **The why** is what the worker saw. A preparation that failed names its
  step (clone, fetch, the base's fetch, check out, merge) and git's
  fault, then the end of git's error output where the operation kept it.
  A command's failure names its exit or signal and the end of its error
  output. A passed deadline says so. A result missing or past its bound
  says which. A delivery not made names the push's outcome and its
  diagnostic. A refusal names its cause. Where jig's answer carries a
  detail (a preparation's, a command's, a start's), the why is that
  detail, within the host's `detail_bytes`. Before sending the answer,
  the root also puts a delivery's cause or a deadline's step in that
  detail. A failed request write names `request.json`; a process setup
  failure names the command and directory; a process gone without an
  exit names that step. A missing or oversized result names exit 0 or
  3 and the stderr tail. The worker's line may keep more of a delivery's
  diagnostic than the bounded answer.
- **On the engine,** when the hub accepts that answer, `hosted-runs.md`, section 1.3's
  operator line, in its form: `<binary> serve: task TASK run RUN attempt
  ATTEMPT failed CLASS: job KIND: DETAIL`, or `refused REASON: job KIND:
  WHY`. A job held for its failures has the way out of a run's (`temper
  help hold`), so the engine's log names each of its failures as it does
  a run's. An assignment the engine cannot encode, which it answers
  itself as refused, is the engine's line alone.
- **Each line** is written once per answer, escaped to one line, its why
  cut to its last 4,096 bytes, as `hosted-runs.md`, 1.3's is. The lines are operator output:
  no fact or turn holds them. A failed job's answer carries its cause;
  jig keeps the last `REASON_BYTES` (128 bytes) as UTF-8 on the retry notice
  and, past its allowance, the hold (jig's `domain/tasks/lifecycle-holds.md`, 1).
  The change's held merge delegate therefore says why it failed, alongside
  its failure class and the way out.

## 5. The delivering job’s checkout

A delivering job's writable repository is the one its items name with a
branch to push, and the engine names one only for a job its change names
as its delegate: that change's repository and own branch, on every
attempt, a released job's too, and a fresh close job's on its change's
release (`../forge/change/repairs-releases.md`, 1). Nothing else makes one writable, neither the
job's authority nor the goal's branch, which a close job starts from and
never pushes. Every other repository of its checkout is read-only, a
context repository or one whose adopted push the forge has refused
(jig's `domain/connectors.md`, section 12) among them. When the command
ends with a delivery due, the worker counts the writable repositories of
the job's prepared checkout: with one, it delivers there; with none or
several, it delivers nothing and fails the job, its detail
`no unique writable repository: saw ` then each repository of the
checkout in the items' order, its name, a space and `writable` or
`read-only`, joined by `, `, as many as fit the host's `detail_bytes`
whole, then `, and N more` for the rest
(`no unique writable repository: saw home read-only`); with no
checkout left to count, `no unique writable repository: no checkout`
(2026-11-12).
