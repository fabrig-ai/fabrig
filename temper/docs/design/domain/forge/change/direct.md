# A change with no pull request

Provisional, 2026-12-15, from Free Ekanayaka's request of 2026-12-14: a
change whose landing rules ask no pull request, the stock's default for a
goal's branch, lands into its branch with no pull request and no CI. Its
checks are its producer's `finish` (the project's `finish` hook, where
its tree holds one, and what the project's `AGENTS.md` tells the agent);
its gates and approvals hold as any change's; and temper lands its squash
by a push straight to the branch. The goal lands into main as before,
through one pull request and CI. This document says only where such a
change differs from `README.md`'s; everything it doesn't name is as
there.

## 1. In one page

- **A rule chooses** (2): a landing rule's `pull_request`, beside `ci`,
  true unless set. A change is **direct** where no rule covering it asks
  a pull request and nothing asks it CI or up to date. The stock's rule 2,
  for a goal's branch, asks none
  (`../../../protocol/configuration/stock-settings.md`, 1).
- **Fixed at its making,** kept on its record for its life (2), so a
  change made before this build keeps its pull request (8).
- **No opening, no checking** (3): its head goes from its producer to its
  gates and its turn.
- **Landed by the land job** (3; `../../worker/jobs.md`, kind 10): its
  head combined onto its branch's tip as the merge train combines a
  member, pushed to the branch as a fast-forward leased on that tip.
- **Under the turn** (4), a landing whose branch asks no pull request
  opens none, and its turn moves the branch by the same job.
- **Gates** read its branch, base and head, and its diff from the forge's
  commits; a rule's approvals are asked in temper (5).
- **Its other steps** read its branch alone (6).
- **Clients** show its changed files with a link to the forge's
  comparison, its finish hook's result and its landing (7).

## 2. The choice

- **The rule's key:** `pull_request`, true or false, beside `ci`
  (`../../../protocol/landing-file.md`, 3), and the member of kind 1's
  value (`../../../protocol/configuration/settings-kinds.md`, 1). Absent,
  it is true: a rule written before it asks a pull request, as every rule
  did, so neither a project's own file nor a deployment's rule changes
  meaning.
- **No CI and no update without a pull request:** a rule asking none asks
  no CI and no up to date. Either set true beside `pull_request = false` is
  a fault of the file at its line and a refusal of a kind 1 rule, in the
  words `../../../protocol/landing-file.md`, 3 gives: CI runs on pull
  requests, and an update is a pull request's (`../updates.md`, section
  1). A project that wants CI on each change keeps pull requests.
- **What the procedure asks of the rules** (`gates.md`, 2, *What the
  procedure asks of the rules*): `Requires` gains `pull_request`, true
  where some rule covering the change, the deployment's or its project's,
  enforcing or not, asks one, and where no rule covers it, as `ci` and
  `up_to_date` are read. A change whose way asks CI or up to date
  (`../../ways/README.md`, 7) asks a pull request too. A deployment's rule
  asking a pull request on every branch so keeps one on every branch.
- **Fixed at its making:** the change procedure's admission reads
  `Requires` for its landing branch once, from the rules and way the forge
  reads, with `Touched::UNKNOWN`, since no head is walked yet (`gates.md`,
  2, *What a change touches*), so a rule by path errs on the side of
  asking. Where it asks no pull request the change is direct: its task is
  admitted with a change's result of kind 2, the repository's, in place
  of kind 1, a pull request, so the core holds its result to that kind
  (jig's `domain/tasks/README.md`, 3). The decision that makes its record
  takes `direct` from the admitted kind (`ChangeRow`'s `direct`), never
  judging it again, and it is never changed.
- **A change made from a work's recipe** (`../../ways/README.md`, 4)
  takes kind 2 only where its recipe lists it among its `kinds` (jig's
  `domain/tasks/recipes.md`, 2), as temper's change recipes do; a recipe
  that lists none is admitted at kind 1 and opens a pull request, so a
  work started before this build keeps pull requests for its changes
  until it moves to newer recipes (jig's `domain/tasks/recipes.md`, 5). Its gates and approvals still follow the rules held at each
  step, as every change's do; whether it has a pull request, and so
  whether CI or an update can be asked of it, does not.
- **Why at its making:** a change can't take a pull request it never
  opened, nor drop one it has, at a step a rule's edit happens to reach:
  read at each step, an edit of the home's `landing.toml` would strand a
  change between the two ways. Fixed once, a change lands the way it was
  made, the upgrade's rule (8) among them.
- **Every producer:** an agent's, the merge job's catch-up, the close job
  and the write job (`README.md`, 1) alike; a direct catch-up of main
  into a goal's branch lands merged, since it brings its upstream's
  commits (3).

## 3. Its way to landing

Under the queue, `README.md`, 2's steps, but these:

```
producing ─► gating ─► queued ─► first ─► landing ─► landed
                ▲                   │         │
                ├─── repairing ◄────┤         │
                └─── resolving ◄────┴─────────┘ (a conflict)
```

1. **Producing,** as step 1. Its result is the head it pushed, which its
   producer's `finish` checked: the project's `finish` hook, where the
   head's tree holds one, must pass before the push
   (`../../../protocol/hooks.md`, 2.1; smith's `domain/run-delivery.md`,
   1.1). Where the tree holds none, the head is taken as pushed. A result
   with a head moves the change on to its gates.
2. **No opening:** it opens no pull request, reopens none and looks none
   up by its branches; no step waits for one, and no step past producing
   needs one.
3. **No checking:** no CI is read at its head and none holds it; the
   runner's re-runs never arise, nor does a CI repair.
4. **Gating,** as step 4; its briefs are 5's.
5. **Queued,** as step 5: every blocking gate and approval holds at its
   head, and its task is not kept by a dependency.
6. **First:** its turn, which it keeps as step 6 says. It is never
   updated and reads no mergeability. One touching `.temper/`, which
   temper's check judges up to date whatever the rules ask
   (`../temper-dir.md`, 4), takes its base first by the merge job, as a
   catch-up's producer does (`repairs.md`): a clean merge pushed as its
   branch and gated again, a conflict left to a resolution.
7. **Landing:** the change delegates the land job
   (`../../worker/jobs.md`, kind 10) with its head, the branch's tip as
   this step read it, and its messages as a member of the merge train has
   them (`../../landing-prepare.md`, 1.2), so that the job combines the
   head onto that tip as the train combines a member: by the train's
   `combine` (`../../landing-settings.md`, 1.5: squashed into a goal's
   branch, merged into main), its head's trailers where its words keep
   none, and merged whatever `combine` says where it brings its
   upstream's commits. The job pushes that commit to the branch as a
   fast-forward, leased on the tip, admitted into the branch's record
   first (`../writes.md`, 2). Its answer:
   - **landed,** at the commit it pushed: the change has landed there,
     and goes on as step 7 says, verifying until cleared;
   - **conflict,** with the files: the change leaves the queue to be
     resolved, as one the forge finds in conflict does (step 6): the
     merge job, then a resolution, its new head gated again;
   - **stale,** the branch not at the tip it was given: no hold and no
     count; the change keeps its turn, reads its branch afresh at its
     next step and lands again;
   - **a job that fails** for anything else (a push refused, its deadline
     passed) is tried again by jig within its tries, then holds the
     change, `its land job failed: WHY`, WHY the job's own words; a
     release lands it again;
   - **a lost answer** is settled by the branch's record (`../writes.md`,
     3): its push confirmed, the change has landed at its commit; refused,
     it lands again.
8. **The rules, judged at the delegation.** There is no merge for the core
   to admit (`gates.md`, 2, *Judged at the merge's head*), so the forge
   judges requirements 5 and 6 at the head in the decision that delegates
   the job, from that step's fresh reads, as the core judges them at a
   merge, and delegates it only where each is met and the change's task
   is not kept by a dependency (step 7, *The merge waits for
   dependencies*). A wait or a refusal is as it is at a merge. The job
   combines exactly that head onto exactly that tip, the lease guarding
   both, so what was judged is what lands. The decision keeps the
   judgement's sign-offs, as a merge's admission does (`gates.md`, 2,
   *Sign-offs kept at landing*).

- **Contained:** a head its branch already contains ends with no change
  before its turn, and has landed from its turn on, as `README.md`, 2
  reads it, from the branch and the base alone.
- **Its commit** on the branch is the squash a member's is: its title,
  its description's first paragraph, its own trailers, then `Change:`,
  `Head:` and `Goal:`, with no `Pull-request:`
  (`../../landing-prepare.md`, 1.2). A goal's landing into main merges
  with no fast-forward, so each change's commit stays in main's history
  (`../branches-closer.md`, 1).
- **Its landed result** (`../../root-translation.md`, section 1) names no
  pull request: its resource the change's branch, as its producer's
  result names it; its words the landed commit's id, its verification
  words, then a line `Landed: squashed into BRANCH as 0123456789ab.`
  (`merged into` where merged), then what the landing passed as
  `README.md`, 2, step 7 says: each gate's verdict and its repairs, and
  no CI.
- **The landing's news** to its goal and to topics (`../topics.md`, 1.3)
  reads the comparison of the branch's old and new tips, as a landing
  with no pull request's files.

## 4. Under the turn

- **Ready without one:** a direct change is ready once its blocking
  judgement gates hold at its head and its task is not kept
  (`../../landing.md`, section 3).
- **A landing whose branch asks no pull request:** whether it does is read
  as a change's is (2), from the train's branch's rules at the landing's
  forming, and kept on its record for its life. Such a landing opens no
  pull request of its own (`../../landing.md`, 2, *open*) and closes
  none as a round ends; it records no merge for a direct member; a member
  with a pull request of its own, made before this build, still has it
  recorded merged, or closed on GitHub (`../../landing-turn.md`, 1).
- **Made below its goal:** a direct landing into a goal's branch is made
  as that goal's child, seeded as a task's follows are (jig's
  `domain/engine/peers.md`), not requested by the deployment
  (`../../landing.md`, 3): jig lets a run write a branch only where it or
  an ancestor holds it, and the goal holds its branch, so the goal's
  hold covers the land job's push. It is funded and escalates as the
  goal's other children do, as a direct change's land job is under the
  queue:
  - *its spend* is the landing seed's budget, cut to what the goal has
    left (its budget less what it and its tree spent and what it has
    reserved), drawn from the goal as its changes' are. With the
    deployment's budgets off (jig's `domain/authority-budgets.md`, 2,
    *What off stops*), nothing refuses it for spend: a goal that holds
    no budget of its own, a milestone's goal, makes it with nothing, as
    it makes its changes. With budgets on, a goal with nothing left is
    refused `Funding`, as a change it made would be;
  - *a make its goal refuses*, for its funding (`Funding`), its task room
    (`Tree`) or its depth (`Depth`), won't pass until the goal is
    widened, so its members are held at once
    (`../../landing-forming.md`, 3), each hold escalating to the goal.
  A direct landing into a branch no task holds takes that
  branch's hold itself, as it holds its members' branches. A landing
  asking a pull request stays the deployment's, as today.
- **Its turn** (`../../landing-turn.md`, 1) moves the branch by the land
  job, given the round's proved prefix and the round's base as the tip:
  that commit pushed to the branch as a fast-forward, leased on the base,
  admitted first. Readback is as there: the tip read as the candidate, or
  holding it, lands every member. The job's answer: landed, read back;
  stale, the round is stale (1 there); a job that fails holds the
  landing, `turn: push of CANDIDATE to BRANCH: WHY`; a lost answer is
  settled by readback. The rules are judged for each member in the
  decision that delegates the job, as the turn's merge is admitted only
  where each member's requirements hold.
- **Judgement gates at a prefix** (`../../landing.md`, section 3) are
  briefed as 5 says: the member's branch in the landing, the train's
  branch's tip as its base and the prefix as its head.
- **Why a push, and not kind 19** (`../../landing.md`, section 11):
  Forgejo has no route that moves a branch but a pull request's merge
  (skein's `forge/vocabulary.md`, 1.2, `UpdateRef`), and GitHub's is not
  built. A worker's leased push is a fast-forward on every forge, admitted
  into the branch's record as every worker's push is (`../writes.md`, 2).
- **GitHub still turns nothing** (`../../landing-turn.md`, 1, *No turn
  without a fast-forward*): its main asks a pull request, which GitHub
  merges no fast-forward.

## 5. Gates and approvals

- **A brief's change section** (`gates.md`, 1; `repairs-briefs.md`), for
  a direct change or a landing with no pull request, gives in place of
  the pull request's number, address, title, body and files: its branch,
  its base commit, the merge base as the tree walk takes it
  (`../tree-walk.md`, 2), and its head; its title and its producer's report, as
  its record keeps them (`README.md`, 2, step 7); and its files and diff
  as the pull request's section gives them, each changed path with its
  contents at the base and at the head, read from the forge's commits,
  the comparison of the base and the head (skein's `Compare`) and each
  file at each (skein's `File`), within that section's bounds. The task's
  words name no pull request. Every brief that gives the pull request's
  section gives this one in its place: an agent's review, a check, a
  person's gate, a repair, a resolution.
- **A person's gate** stays a task in Needs you (`gates.md`, 1), its
  words as a review's.
- **A rule's approval** (`gates.md`, 2, requirement 4) on a direct change
  is asked in temper, as the owners' sign-off is
  (`../temper-dir.md`, 5.1 to 5.3), of the approval's role in place of
  role 0: a person task of the change's, addressed to that role, one open
  at a time for each approval still short; taken and answered only by a
  person holding that role, never a service; an approval of its state,
  at exactly the change's head, counting once for its person, so that
  `people` distinct people meet it; "cannot do it" a request for changes,
  which the change repairs, as an owner's is, with its own `Repair` and
  the words kept the same way; a new head asking again. No review on the
  forge counts for it and no forge account is needed, so the root's
  eligibility check (`gates.md`, 3) counts the project's people holding
  the role. The approvals' rows under Needs you (`questions.md`, 2) are
  for changes with a pull request: a direct change's asks show as the
  person tasks they are.
- **The owners' sign-off** on a direct change counts the approval in
  temper alone (`../temper-dir.md`, 5.3), its ask's words naming its
  branch in place of a pull request.
- **Sign-offs kept at landing** (`gates.md`, 2) take these approvals in
  temper as they take the forge's.

## 6. Its other steps

- **Drift** (`drift.md`, 1) is its branch's alone: moved, or deleted,
  with no write of temper's explaining it. No pull request closes, goes
  missing, is retargeted or is merged by someone else; a head someone
  pushes into its landing branch is a contained head (3).
- **A release** (`repairs-releases.md`) re-enters at gating at the head it
  reads, never at opening or reopening. A branch deleted is made again at
  the head temper last knew where the forge still holds that commit;
  where it doesn't, the change holds again, saying so.
- **Questions and early starts** (`questions.md`, 1) are any change's: a
  change started from a direct dependency starts from that dependency's
  last head, which its producer's `finish` checked.
- **A cancel** (`README.md`, 4) deletes its branch and closes nothing. Its
  result's words name its last head, readable on the forge while the
  forge keeps it.
- **Repairs** of a gate's verdict or an approval's request for changes are
  any change's (`repairs.md`).

## 7. What it keeps and what clients show

- **Its record** keeps `direct` (2); and, for every change, how its last
  head was checked: by its finish hook (an agent's `finish` delivered it
  and its tree holds `.temper/hooks/finish`, or the finish job passed
  it, `../../copies/offers.md`, 4), by no hook (an agent's `finish`
  delivered a tree holding none), or not at all (no finish ran at it:
  temper's merge made it, for an update, a catch-up or a resolution, or
  another job, or a person pushed it); and the head's merge base with its
  landing branch, where its delivery read one. Both come from the
  worker, which reads them as it delivers, the merge base being the one
  a change's claims are read from, and sends them with the push's
  admission (`../../worker/checkouts-push.md`, 1, *A change's claims ride
  on it*); the engine reads no repository. The merge base is the tree
  walk's second source (`../tree-walk.md`, 2), so briefs, the panel's
  comparison and a change's walk read the change's own edits where the
  forge names no merge base, as Forgejo's doesn't without a pull request.
  Both are kept with their head, so a landed change keeps its own.
- **Its panel** (`panel.md`, 1) carries `direct`, its head's checks and,
  for a direct change, its base commit, the forge's address of the
  comparison of its base and its head, and its changed files as the
  forge's comparison last named them at that head, read once per head and
  kept in the forge's working set beside its review facts: none after a
  restart, or once it has landed, until a step reads them again, the link
  standing alone meanwhile.
- **Clients** show a direct change with no link to a pull request: its
  changed files and a link to the forge's comparison, the forge's own
  diff of them; its finish hook's result; and its landing, the branch it
  landed into and its commit. The web's task page
  (`../../../client/pages/task.md`, 3; `../../../client/forge/README.md`,
  2.2), `change show` (`../../../client/ctl/areas-forges.md`, 1) and the
  TUI's change page (`../../../client/tui/pages/change.md`) draw them.

## 8. Upgrades

- **A change made before this build** reads with `direct` false: it opens
  its pull request, or keeps the one it has, and lands as it would have.
  Its stored record converts as it is read: a field added with its
  default (skein's `data/codec/layouts.md`, 2;
  `../../../protocol/store-versions.md`, 1).
- **A landing formed before this build** opens its pull request, as
  before.
- **A work started before this build** keeps recipes listing no `kinds`:
  its changes open pull requests until it moves to newer recipes (2).
- **A rule stored before this build,** kind 1's, reads `pull_request`
  true; a home's file with no such key reads it true
  (`../../../protocol/landing-file.md`, 8).
- **Its head's checks** are unknown on a change made before, until its
  next head is read.
- **The land job** is placed only on a worker that declares kind 10
  (`../../worker/jobs.md`, 1); a change waits for one, as a job of a kind
  no worker declares does.

## 9. Testing

Worlds of `temper/tests/engine/domain` (`../../../testing/README.md`),
each a story driven to its end:

- **A goal under the stock:** its changes land into its branch with no
  pull request and no CI, then the goal lands into main through one pull
  request and CI; and the same under the turn.
- **Each gate on a direct change:** an agent's review, a check, a
  person's gate, a rule's approval asked in temper, and the owners'
  sign-off.
- **A project's rule keeping pull requests** for its goals' branches:
  every step as before.
- **Upgrades:** a change and a landing made before, converted, keeping
  their pull requests.
- **The land job's answers:** a conflict, a stale tip, a lost answer and
  a failure.

The land job's own, in the worker's world (`temper/tests/worker/domain`).

## 10. Open questions

- **A cancelled direct change's work** stays readable only while the
  forge keeps its head, no pull request holding it. Default: its result
  names its head.
- **GitHub's turn** for a train with no pull request could move its
  branch by the same push. Default: still refused, since main asks one.
- **CI on a direct change's head,** for a project whose CI runs on pushes.
  Default: none is read; a project wanting CI keeps pull requests.
