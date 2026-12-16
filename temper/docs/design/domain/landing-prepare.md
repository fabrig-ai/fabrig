# Preparing a landing

This document holds preparing landing candidates and rounds, split from [`landing.md`](landing.md).

## 1. Prepare

### 1.1 Rounds

- **A round** is one stack: its base, the train's tip read afresh as it
  starts; each member's head, read afresh, and whether the base
  contains it (1.2); the train's upstream's tip,
  read afresh, where the train has an upstream (1.2); each member's
  prefix, the commit the prepare job pushed for it, and how it combined
  the member, merged or squashed; and its pull request, from the top's
  branch. The top is the last member with a prefix; its prefix is the
  round's candidate. The landing's rounds are counted from 1.
- **A branch per member:** member n's, n its number in the landing from
  1 (`landing.md`, section 12), is `temper/<root>/l<task>`, the landing's own branch,
  for the first member, and `temper/<root>/l<task>-<n>` for each other
  (`forge/branches.md`), the landing's task; each held by the landing
  from its making, since its members are sealed. The round's job pushes
  each member's prefix to its branch, expecting the branch new; a member
  whose conflict the stack left (1.4), or that left, has none in that
  round.
- **A round ends** at its turn, when a member leaves after the job
  stacked it (`landing.md`, 4.3), but for a unit a whole search blames, or when its base
  goes stale (`landing-turn.md`, section 1). Ended
  unlanded, the landing closes the round's pull request and deletes the
  branches of its first changed member and of every member above it,
  its own effects (`landing.md`, section 11), before anything else, so that the next
  round's job finds them new: from the member that left, or every
  member's for a stale base. With no member remaining, no next round
  needs new branches: task closure releases them instead, without a
  separate kind-15 effect. The members below keep their branches,
  prefixes and receipts. A prepare still running settles before cleanup;
  its delivered prefixes are read and retained even when the round ends
  before preparation recorded them. A restart at that boundary resumes
  the same cleanup before any new prepare. Once the cleanup is
  answered, the next step is due at once: the next round's prepare, its
  opening, its proof and turn, or the landing's end, reading no fact of
  the ended round (`landing-waits.md`, 3).
- **Its cleanup finds first, and holds on a refusal**
  (`forge/releases.md`): it reads the round's pull request and each
  branch it would delete before it writes. One closed or merged, or a
  branch the forge no longer has, is released already; a branch whose
  hold another task holds is not the landing's, and nothing is written
  for it. A close or a deletion the forge refuses or fails, or a branch
  another holds, holds the landing, `cleanup` (`landing.md`, 4.2), its
  words the account `forge/releases.md`, 2 gives: the write is never
  sent again on its own. The words are kept with the round, so a
  restart keeps them. A release of the landing's task, whichever of its
  holds it lifts, reads the cleanup's pull request and branches afresh
  and tries again what is left; a refusal again holds again.
- **The next round** takes the members still in the landing: its job
  stacks only those above the last kept prefix, onto it or onto the
  base (1.2); with none, the last kept prefix is its top, and no job is
  made. Its receipts hold for every key that did not change.
- **A member whose head the base contains** has landed already, by
  another hand: nothing is merged for it, its change is told it landed
  at the base, and the stack goes on without it.
- **Released** as the landing closes: its branches deleted, as any held
  branch's release does (`forge/branches.md`); one never pushed is
  dropped with no write.

### 1.2 temper's merge train

The default, for a project with no prepare command:

- **A job** (`worker/jobs.md`, kind 1, `prepare`), delegated by the
  landing, pushes under its branch holds (jig's `domain/tasks/holds.md`,
  1). It checks out the train's repository by the round's starting
  commit, its base or last kept prefix, and combines each member above
  onto the prefix below in landing order by its own `combine` where its
  share names one (`landing-share.md`, 4), else by the train's `combine`,
  the project's (`landing-share.md`, 4: its home's `[defaults] combine`,
  else the stock's, `landing-settings.md`, 1.5). Once all
  are combined, it pushes each prefix to its member's branch, expecting
  it new, lowest first. temper's prepare runs no project command. The
  two ways use `../protocol/tooling.md`, 4's messages:
  - **merge:** the head merged, no fast-forward, the prefix below as
    the first parent and the head as the second, committed with the
    member's merge message: its title, its description's first
    paragraph, and its change, pull request and head as trailers,
    with its goal's for a train into its repository's main;
    no pull request's for a member with none
    (`forge/change/direct.md`, 3);
  - **squash:** the same merge, its tree committed as one commit whose
    only parent is the prefix below, with the member's squash message:
    its title, its description's first paragraph, then its own
    trailers, and its change, pull request, head and goal as trailers
    (`../draft/squash-in.md`, section 3), the pull request's left out
    where it has none. A squash whose tree is the one below's is still
    a commit. The land job combines one member so onto its branch's tip
    (`worker/jobs.md`, kind 10).
- **The head's trailers:** the trailers a member's squash keeps come
  from its producer's words, or, where the words keep none, from its
  head commit's message (`../protocol/tooling.md`, 4, TRAILERS), which
  the job reads in its own checkout, where it fetched the head, as it
  squashes the member: the round asks for them in its request
  (`head_trailers`, `../protocol/tooling.md`, 4), and reads no list of
  commits for them. A member the job merges, or one whose words keep
  trailers, reads none.
- **Whether the base contains the head** (1.1) is told by one bounded
  read: the first page of the commits after the base up to the head
  (skein's `Read::Commits`), and no other page, whatever the member's
  history. A page the forge refuses waits `read`, as the round's other
  reads do (`landing-waits.md`, 3). Where that page holds the head, its
  trailers go into the member's `squash`, so that a worker of an
  earlier build, which ignores `head_trailers`, squashes as it did, as
  far as one bounded read reaches; a page too large for its answer, or
  one without the head, gives none. A worker of this build reads them
  from its checkout all the same, from the same commit. The round
  keeps those trailers alone, never the message, and only for its job:
  they go with the decision that makes the job into its request, and
  none is stored, since every job is made after a fresh gather (*Lost
  or partial*, below) and keeps the request it was made with.
- **Why the checkout:** the list comes oldest first, so the head is on
  its last page, and each page past the first costs the forge another
  answer over the whole range: read page by page for the head's
  message, every round on a long goal's branch paid for every page,
  even for a member whose message takes no trailers. The job already
  holds the head. Giving the trailers back in the job's result was
  turned down: the squash that keeps them is made in the job, before
  any result, and a result of 4,096 bytes (`worker/jobs.md`, 2) could
  not hold five members' trailers of up to 4,096 bytes each.
- **A conflict:** a member that cannot merge cleanly onto the prefix
  below is first told apart. In the same job it merges the
  conflicting head onto the round's base: a conflict there is with
  the branch and uses that merge's files. Otherwise it conflicts only
  with an earlier member and uses the stack's files. A member stacked
  directly onto the base conflicts with the branch. The job then runs
  the repository's hooks on it (1.4). A member whose conflict they
  settle stays, its prefix the settled merge. One they leave is
  skipped, and the job stacks the next on the same prefix. A conflict
  left with the branch makes its change resolve (`landing.md`,
  section 3). One left with an earlier member alone waits first in
  line: once that member lands, any conflict is with the branch.
- **Authored and committed** by the repository's git identity
  (`../protocol/credentials-git-identities.md`, 1), both ways: the identity the
  deployment's agents' commits carry, and temper's own.
- **A goal's branch reads one commit per change,** its title and
  trailers naming the change's task, pull request, head and goal, after
  the change's own trailers, and a
  merge for each catch-up or resolution of main
  (`../draft/squash-in.md`, sections 2 and 6); a goal's landing into
  main is a merge titled with the goal's title, its trailers the goal's
  landing change's and the goal's, which `../testing/qa/landings.md`, 4
  reads.
- **Why merge or squash** is `../draft/merge-queue.md`, 5.3: a goal's
  branch goes on after it lands, and merges onto main; a change into a
  goal's branch ends when it lands, and squashes. A squash meets the
  conflicts its merge would, and has its tree, so its keys (`landing-proof.md`, 1.1).
- **What the branch holds stays.** A member's combination is git's
  merge of its head onto the prefix below, so a head that holds the
  prefix brings its own tree whole: git counts what the head merged as
  merged. A head's merge claims only what its tree keeps
  (`../protocol/git-operations.md`, 1.7; `worker/checkouts-push.md`,
  1), so a landing takes off the branch nothing but what the change's
  own edits undo.
- **A member that brings its upstream's commits is merged** whatever
  `combine` says: one whose head holds a commit the round's base lacks
  and the train's upstream holds, as a catch-up of main made as a
  change into a goal's branch does, so that those commits stay the
  upstream's. A train's upstream is the branch its own branch was made
  from and lands into, a goal's own branch's base (`forge/branches.md`,
  1); a train into a repository's main, or into a branch no goal holds,
  has none. The job tells, from the upstream's tip the round read
  (1.1), given in its request (`worker/jobs.md`).
- **Its outcome:** a successful report's `combined` member is taken at
  the fresh tip of its branch, with the reported combination. The branch
  is held exclusively for this round and delivery precedes the report;
  an additional commit-range read cannot refuse that delivery. The round
  retains each reported combination and conflict before reading
  its prefixes, so a read waiting for client room or a restart cannot
  consume that report. A changed round discards the earlier round's
  combinations while keeping departed members' conflict words.
  The engine reads each member's branch afresh once the job has ended.
  Without a successful report, its tip is recognized as the member's
  prefix when its parents
  are the prefix below and the member's head, a merge, or the prefix
  below alone with the member's head in its `Head` trailer, a line of
  its message's last paragraph, a squash (skein's `Read::Commits`); the
  round keeps which. Those commits are read from the prefix below up to
  the tip, oldest first, page by page until the tip or the range's
  end, however many pages a member's history takes: the tip is the
  range's newest commit, so a reader that stopped at a page count would
  never take the prefix of a member with a long history. A page the
  forge refuses waits `read`, bounded by the stall
  (`landing-waits.md`, 3). The prefix
  below is that of the nearest member below with one in the round, or
  the commit the round stacks from. A prefix taken this way, without
  the report, counts as settled (1.4). A member the job's result names
  in a conflict leaves (`landing.md`, 4.3), saying which.
- **A job's own failure** (a preparation that fails, a push refused, a
  deadline passed) is the project's, not a member's: jig tries it
  again within the job's tries, then holds it, and the landing holds,
  saying so (`landing.md`, 4.2).
- **Lost or partial:** a job whose attempt is lost is tried again by
  jig, in the same child. Before each delegation, and once a job has ended, the landing
  reads its members' branches: each prefix found there in order, each
  on the one below, for the round's base and that member's head, is
  taken, and a job is made only for the members above the last taken.
  At each step the landing reads afresh whether the round's prepare
  lives, has answered or is absent, from jig's context and its job
  record, never from its own marks: it waits while it lives, reads an
  answer first, and asks once again where it is absent
  (`landing-preparing.md`). A failed prefix
  read is no evidence of an absent push. A base found stale as preparation
  ends closes that round before proof. After cleanup, the next round reads
  its new base and advances its preparation number before asking for its
  suffix: an earlier round's admitted job cannot keep that suffix waiting.
  Before that base is initialized, no prepare report belongs to the new
  round: repeated reports and retained combinations from the ended round
  are discarded before its branches are read, including after restart.
  A repeated job compares each rebuilt prefix's whole tree with the
  existing branch, including Markdown paths, and checks that the existing
  tip contains the prefix below and, for a merge, the member's head.
  Where they agree it reuses that tip before stacking the next member,
  so the chain keeps the earlier delivery's commits. A create refused
  because that same tip is already there is verified by fetching it and
  counts as delivered. A failed job after which the read takes no new
  prefix holds the landing.
- **Not drift:** the landing's branches are its own, written only by
  its jobs under its holds; no member's own branch is written.

### 1.3 The project's tooling

- **A project's prepare command,** named in its landing settings, runs
  in the same job, at the home's pinned revision, with no model and no
  forge credentials: it may regenerate derived files and settle
  conflicts its rules know, and makes the prefixes the job pushes to
  the members' branches as temper's own does. Its conflict sends the
  member to a resolution as 1.2's does.
- **Its contract** (the arguments, the files, their formats, the
  environment, the exit codes) is `../protocol/tooling.md`.

### 1.4 Settling a conflict in the stack

temper's own prepare (1.2) runs the repository's `pre-merge` and
`merge` hooks on a member whose merge conflicts, as its change's merge
job would, and a member whose conflict they settle stays in its round
(`../draft/archive/settle-while-stacking.md`, sections 4 to 7).

- **Where:** at a member whose head does not merge cleanly onto the
  prefix below, whether the conflict is with the branch or with an
  earlier member, once the job has told which (1.2), and only where
  its request asks for the hooks (`../protocol/tooling.md`, 4,
  `hooks`), as every request this build's engine makes does. A clean
  merge runs no hook, so a round with no conflict costs no more than
  before. A project's prepare command (1.3) settles its own conflicts.
  Under `queue` nothing changes: a change's own merge job runs the
  hooks (`forge/change/repairs-resolutions.md`, 1).
- **How, as its change's merge job would merge it**
  (`worker/jobs.md`, 2, kind 1; `../protocol/tooling.md`, 4.1 and
  4.3): from a clean checkout of the member's head, `pre-merge` where
  the head holds it, then the prefix below merged in, not committed,
  then `merge` where anything is still in conflict. This is a
  resolution's orientation: HEAD is the member's head, stage 2, and
  the prefix below is the commit merged in, stage 3. So each rule
  settles a file as it does at that change's own merge: the journeys'
  rule takes the prefix's copy, and the baseline rule declines an
  incoming-only `# Raised:` line (fabrig's `tools/merge/README.md`).
- **Settled:** nothing is left in conflict once `pre-merge`'s trees
  are merged, or `merge` exits 0 with no file unmerged and none still
  marked, as a merge job's delivery is checked
  (`../protocol/tooling.md`, 4.1). The job commits the tree the hooks
  staged in the index, and nothing else of the work tree, as the
  member's prefix by its `combine` (1.2). Under `merge` the commit has
  two parents, the prefix below first and the member's head second,
  and the member's `message`. Under `squash` it has one parent, the
  prefix below, and the member's squash message. A member that brings
  its upstream's commits is merged, as ever. The next member is
  stacked onto that prefix.
- **Left:** otherwise the job abandons that merge, checks out the
  prefix below again, clean, and skips the member as 1.2 says, with
  the kind and files of the merge that told it apart and why the
  hooks left it (`../protocol/tooling.md`, 4, `left`). The member
  leaves as `landing.md`, 4.3 says, with its whole unit and its
  dependents. A hook never fails the prepare job, and a job's own
  failure keeps its meaning (1.2).
- **One clock:** the job's deadline is the longer of 10 minutes and
  the hooks' ceiling, the deployment's `forge.hook_timeout_max_ms` in
  whole seconds (`../protocol/configuration/limit-settings.md`, 2.3),
  as a merge job's is that ceiling (`worker/jobs.md`, 2). The
  job runs a hook only where what is left of its deadline covers that
  hook's time and a margin for the stacking and the pushes still to
  come (`worker/jobs.md`, 2, kind 1). Otherwise the member leaves,
  its reason `deadline`, and no more hooks run in that attempt. A
  retry starts its clock again and runs the hooks for the members
  above the prefixes found pushed (1.2).
- **The train waits on it:** while a hook runs, the round is held in
  its preparation, where without the hooks the member would leave and
  the train go on without it. One settlement costs a hook's run. It
  saves the member's resolution, its wait for a later round and, in a
  batch, the stack above it being made again
  (`../draft/archive/settle-while-stacking.md`, sections 2 and 6).
- **A settled member is an ordinary member.** Its prefix is pushed,
  keyed by its tree (`landing-proof.md`, 1.1), proved at the top with
  the others, probed and blamed as any other (`landing-search.md`, 4
  and 7). Its judgement gates' `clean` verdicts don't carry over a
  settled conflict: they are asked again at its prefix, and the
  landing waits for them there (`landing.md`, section 3).
- **Kept with its prefix:** as the landing takes a settled member's
  prefix from the job's report (1.2), the member keeps its settlement
  beside it: how many files the hooks settled and their sample, as
  the report gives them. So a restart keeps it too. A prefix taken
  without the job's report (1.2, *Lost or partial*) can't show that
  it merged clean, so it counts as settled, its files unknown. A
  prefix rebuilt in a later round drops its settlement, and runs the
  hooks again if it conflicts again (1.1).
- **Seen:** a `settled` event in the landing history
  (`landing-history.md`, 2.2), the settled member's line in `landing
  show` (`landing.md`, section 14), and the repair brief of a member
  settled at the prefix it is repaired at (`landing-search.md`, 7;
  `landing-proof.md`, 2.3).

## 2. Open questions

None.
