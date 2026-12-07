# The fake forge, laid from facts

Provisional, 2026-12-06. How an owner builds a repository's state on the
fake forge's domain (`forge.md`, section 2) straight from facts, with no
history played, and hands it to a forge in another process by its image.
Its first owner is temper's playground, whose arrival is laid from a seed
(`temper/docs/design/draft/playground-seed.md`, 3.2).

## 1. In one page

- **Laid, not played.** The domain's `lay` module, beside its scenario
  functions, writes state as the live calls would have left it: commits,
  branches, issues, pull requests open or merged, comments, and a head's
  checks, each ended with its verdict or pending with the time it has
  left. A laying call is no call of the boundary (`forge.md`, 2.1): it
  answers at once, draws nothing, observes nothing, sends no hook, counts
  nothing in the tally and starts no CI.
- **What exists is used as it is:** a repository and its seed issues
  (`forge.md`, 2.2), a user's permission (`scenario::grant`), and the
  protocol layer's setup rows, a collaborator and a repository's hook
  (`forgejo.md`, section 1). The bot's collaboration and the repository's
  hook are laid by those; `lay` adds only what the domain lacked.
- **Names are known as they are built.** Commits take the store's count
  from 1 (`forge.md`, section 3), and `lay::commit` answers the id it
  took; issues and pull requests take the numbers their facts give. So
  whoever lays knows each head's name and number, and writes the same
  ones into its own records.
- **Times are offsets.** Each fact says how long before the laying it
  happened; the laying reads the clock once (section 2.1).
- **Then the ordinary rules.** A laid domain goes on as any: a pending
  check ends at its time and its verdict is reported, hooked, sequenced
  and queued as a played one's is (section 3).
- **Handed over by image** (section 4): the peer's image (`forge.md`,
  2.7 and 5) carries a laid forge to another process, and a restored
  timer is due its time left after the restored domain's first reading.

## 2. The calls

### 2.1 One reading of the clock

- **One env for a laying.** Each call that keeps a time takes the env
  its laying read once and the fact's `ago`, how long before that
  reading it happened. A forge time is the forge's clock (`forge.md`,
  2.3) as it read `ago` before the env's `now`, at its resolution; a
  commit's time is the env's wall less `ago`, in seconds, as a commit's
  time is kept (`forge.md`, section 3).
- **It reads the env as an entry point does:** the domain's clock, wall
  and now become the env's, its clock never below its floor, so that an
  image taken after the laying keeps the laying's reading as its last
  (`forge.md`, 2.7) and a pending check's time left counts from it.
- **Times are taken as given.** A laying refuses what would break what
  the domain holds true: a missing branch, commit or item, a number
  taken, a table full, a name or text past the limits, a CI state its
  configuration could not reach. It judges no fact's plausibility, an
  order of times among them: whoever lays checks its facts before
  (`temper/docs/design/draft/playground-seed.md`, 5.1). A refused call
  changes nothing.

### 2.2 Commits and branches

- **`lay::commit`** stores a commit of a whole tree on no parent, one
  or two, with its message and its time, and answers its id. It refuses
  as `commit_tree` does (`forge.md`, section 3), and stores an unchanged
  tree as that does.
- **`lay::branch`** places a branch of a repository at a commit of the
  store, making it or moving it. The repository then has the commit and
  every commit before it, by both parents, as a push uploads them. An
  open pull request the branch heads follows it, as on a push; nothing
  else moves: no observation, no CI, no hook, no protection asked, and
  no mergeability check started. It keeps no time: a branch has none.
- **`lay::drop_branch`** removes a branch of a repository, as a merge's
  deletion of its head branch leaves it, so a branch a merged pull
  request needed as its base while it was laid can be gone afterwards.
  It refuses the default branch (`Refused`), a branch an open pull
  request heads or bases (`Refused`), and a missing one
  (`Missing(Branch)`). The commits stay the repository's; as
  `lay::branch`, it observes nothing, hooks nothing and keeps no time.

### 2.3 Issues, pull requests and comments

- **`lay::item`** lays an issue, or a pull request where its fact has a
  pull, at the number the fact gives, by its author, with its title and
  body, opened `ago`; no label, dependency, reviewer or review. The
  number must be past the repository's last (`Exists` otherwise);
  numbers between stay unused, as before a seed's first (`forge.md`,
  2.2), and the next live item follows the highest.
- **A pull request open** is at its head branch's tip: the branch and
  its base are the repository's, the fact's head commit is the tip
  (`Stale` otherwise), and no open pull request has the same head and
  base (`Exists`). Its mergeability is read as settled.
- **A pull request merged** names its head commit, the commit its merge
  made and when. The base must contain that commit, from its tip (`Refused`
  otherwise); the repository gains the head commit and its ancestry. It
  reads closed and merged at that commit, its head and branch names as
  given, whether or not its head branch is there; its updated time is
  the merge's.
- **`lay::comment`** lays a comment on an item by its author, made `ago`,
  and answers its id from the domain's count. The item's updated time
  becomes the comment's where it is later, as a live comment moves it.

### 2.4 A head's checks

- **Once per head.** `lay::checks` lays the CI of one commit the
  repository has and no status names yet (`Exists` otherwise): one
  state per context of the repository's checks, in their order, under
  its configuration (`forge.md`, 2.3; `forge-ci-sequences.md`), by the
  user who pushed it, started `ago`. Its run binds the lowest-numbered
  open pull request whose head it is, as at a start, so a head's checks
  are laid after the pull requests it heads.
- **Each context's state** is one of three:
  - *ended*, with its verdict, passed, failed or skipped, at its time:
    its status and its job as a verdict leaves them. Its job's steps and
    log are derived when read from the configuration, the cue and the
    head, as a played job's are, so its lines are a played one's;
  - *running*, pending with the time it has left: its timer is armed
    that long after the env's `now`, and its verdict is decided at its
    end by the cue and the head, as a played one's is;
  - *blocked*, in a sequence, waiting for its predecessor to end.
- **Only states CI reaches** (`Refused` otherwise): a state for each
  context; in parallel checks, ended or running each; in a sequence,
  ended ones first, then at most one running, then blocked ones, and
  blocked ones only after a running one.
- **As a start leaves it:** the run's id and number, its jobs' ids, the
  statuses' links and job references follow the same counters and
  rules as `ci::start`'s, so every read, the pull request's statuses,
  checks, runs, jobs, steps and logs, answers as it would at that state
  of a played run.

## 3. After the laying

- **A laid domain is an ordinary one.** Every rule of `forge.md`, 2.3,
  applies from its first pass: a running check reports at its time, its
  status replaced, `Change::Job` hooked with its verdict where the
  repository is hooked, the queue told; a sequence's next job starts and
  draws its pace as after a played verdict.
- **Its draws go on as a fresh domain's:** since a laying draws nothing,
  a domain laid and then called draws what one only seeded would.
- **Its reads tell what was laid,** for whoever checks it against its own
  records (`temper/docs/design/draft/playground-seed.md`, 5.2): the
  branches and their tips, every item by `inspect` with each pull
  request's head, base and merge, and each head's statuses, runs, jobs
  and logs. No read is added. One inspection is, beside `Domain`'s
  others (`inspect_protection`): `Domain::check_contexts`, the names of a
  repository's CI contexts in their order, with no effect, so whoever
  lays a head's checks knows how many states to give.

## 4. Handed over

- **By the peer's image.** An owner that lays a forge for a peer in
  another process builds the forge as that peer's owner would, from the
  same configuration and seed, lays on it, and takes the peer's image
  (`forge.md`, 5); the other process restores it before its first pass
  in place of its seed. The image keeps every laid fact, the protocol
  layer's setup rows among them, as it keeps any state (`forge.md`, 2.7).
- **Or by the domain's image alone,** where the protocol layer's setup
  is not the laying owner's to make, its accounts and tokens drawn
  where the peer starts: the owner lays on a domain seeded as the
  peer's owner seeds it, under the same configuration, and takes
  `Domain::image`; the other process builds its forge's domain by
  `Domain::from_image` in place of its seed, before its first pass, and
  seeds its protocol layer as for a new forge. A grant or a hook is
  then the layer's to make after the start, so the owner lays none, and
  lays its items by a user the layer's seed keeps
  (`temper/docs/design/protocol/setup/playground-laying.md`, 5.3).
- **A restored timer keeps its time left.** Timed work restored from an
  image is due its time left after the restored domain's first reading,
  its first `step` or `fire`, never after the clock's zero: a native
  host's clock reads far past zero, and a check laid with a minute left
  ends a minute after the forge that restored it starts.
- **Times read the same in both processes** where they share a clock,
  as two processes of one machine share its monotonic clock; elsewhere
  the restored clock's floor keeps every laid time in its past
  (`forge.md`, 2.7).

## 5. Checking it

- **The domain's step tests** (`src/tests/`): each call's state read back
  through the ordinary reads, and each refusal leaving nothing; a laid
  running check ending at its time with the observations and hooks a
  played check on the same head and configuration makes at its end; a
  sequence's blocked job starting after its predecessor's laid end; an
  ended job's steps and log read as a played one's; a laid domain's
  draws unchanged; and a laid forge's image restored with every read
  the same.
- **The handover,** in the peers' world (`tests/fake-peers`): a forge
  laid with the bot's collaboration and the repository's hook, imaged and
  restored by a fresh peer whose clock reads far past the laying's: its
  reads the same, and its running check ending its time left after the
  restored peer's first pass; and a domain's image alone handed to a
  freshly seeded peer the same, its layer's accounts the new ones.
- **Its time:** a laying of the playground's size, timed by its test's
  run, and the image taken and restored, each reported with the goal
  that builds it. The figures inform; no budget is set from them here.

## 6. Later

- **Laying more** as a seed needs it: a closed issue or pull request,
  labels, reviews, a dispatched run, a check waiting for a runner, a
  rerun. Until then a laying has none of them.
