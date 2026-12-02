# A work's documents

Provisional, 2026-11-30, from `../../draft/one-door.md`, sections 3.3 and
4.1 (`../../draft/one-door.execution.md`, C2), taking the place of
`../forge/goal-plan.md`'s `.goal/` for every goal but those of the build
before (10). A piece of work's **documents** are what it writes for
itself or hands on and the project doesn't keep: a goal's plan and the
shapes its changes share, a chat's drafts and notes. They are no file of
the repository: they live in a git ref of the work's own under
`refs/temper/`, on no branch, in no history and in no pull request. This
document is whose they are, where a run holds them, how the host saves
them, how a goal's changes read them, what an offer keeps of them, how
they are kept once the work ends, how `temper ctl` reads them, and what
the forges were checked for.

## 1. In one page

- **Two kinds of work hold them** (2): a goal, for its design writers'
  runs, and a chat holding a copy (`../copies/README.md`). Each has one
  ref, `refs/temper/<prefix><root>/d<task>`, on its project's home.
- **A directory of the run's workspace** (3), beside its repositories
  and outside every one, named in its brief: regular Markdown files at
  its top level, at most 32, each at most 65,536 bytes, 262,144 in all.
- **Saved by the host alone** (4), as each delivery is made and as each
  run ends: a commit of the directory onto the ref's head, pushed under a
  lease at the head temper keeps. A save refused or failed keeps the
  last saved commit, and the work is told.
- **Read by a goal's changes** (5), read-only, at the goal's head of
  them as each of their runs is assigned; a new commit reaches each live
  run on the goal's changes as news, with the change it makes.
- **An offer keeps their commit** (6), in its receipt, pinned by the
  work's ref itself.
- **Kept** (7): the ref stays once the work ends, and its last version
  is kept on the work's record.
- **Read through `temper ctl`** (8): `documents show`, `documents
  versions` and `documents change`, for the pages to draw later.
- **On both forges** (9): pushed and fetched by git as any ref, firing
  no push event or CI temper relies on, each file linked by commit.
- **`.goal/`** (10) is ordinary content for every goal of this build; a
  goal of the build before that holds its plan there keeps it there
  until it closes.

## 2. Whose, and where

- **A goal's,** tracked, holding its own branch g (`../forge/branches.md`,
  1): written by its design writers' runs, the designer's and the
  coordinator's (`../forge/branches.md`, 3), and read by its changes (5).
  They are the goal's plan: the brief's line names them so
  (`../forge/goal-plan.md`, 2), and the stock's `design` file says to
  write the plan at the path the brief names.
- **A chat's,** one holding a copy: written by its runs. They hold its
  drafts and notes where the project's guide names no place for drafts;
  where it names one, a draft is a file of the copy there instead
  (`../../draft/one-door.md`, 3.3).
- **No other work holds any:** a change, a closer, a milestone, a
  standing role or a chat of today's pages, which holds no copy, gets
  none of its own. A design session keeps its document in the store, as
  today.
- **The ref:** `refs/temper/<prefix><root>/d<task>` on the project's home,
  `<prefix><root>/` as the work's branches are named
  (`../forge/branches.md`), the task the work's. A ref outside
  `refs/heads/` and `refs/tags/` is no branch: a plain clone doesn't fetch
  it and the forges list it among no branches. Not being listed is no
  access control: whoever can read the repository can fetch it, so a
  project on a public repository publishes a work's documents as it
  publishes a chat's saves.
- **Made by its first save** (4), at no base: a work that never writes a
  document has no ref and makes no write.
- **Or started at an offer's:** a work started by accepting a chat's
  offer for a way that takes `documents` (`../copies/offers.md`, 3.2),
  an agent or each goal of a milestone, starts at the offer's documents
  commit: its record is made at the accept with that commit as its head
  and the chat's ref as its **source**, where the commit is read from
  until the work has a ref of its own, and its first save, a child of
  that commit, makes its ref. A work started from an offer with no
  documents commit starts with none. A change started so holds no
  documents of its own: its agents read the chat's (5).
- **No holding:** the ref is no resource of jig's. Its one writer is the
  host, for the work's own run, admitted by the engine at the head the
  work's record keeps (4); nothing else writes it, and nothing deletes it
  (7).
- **Its record** (7): the forge child's, keyed by the work's task: the
  repository, the ref's name, its head as temper's settled saves leave
  it, and the last save, its outcome, its run and when.

## 3. In a run's workspace

- **A directory of the workspace,** a sibling of its repositories'
  (`../worker/checkouts.md`, 1), never inside one, so no git of the
  project's tracks it and nothing of it is committed, delivered or
  saved with a repository. Its name is the first of `documents`,
  `documents-2`, `documents-3` and so on that none of the workspace's
  repositories takes. smith is given it as a plain directory, not a git
  repository (smith's `protocol/host.md`, 5.5): the agent reads and
  writes it with its file tools, as its *Checkout* section lists it, and
  no check runs in it.
- **Prepared** at the commit the assignment names: the ref fetched by
  its full name, the work's own or, while it has none, its source's (2),
  the commit taken where it is the ref's tip or reachable from it, its tree's regular files at its top level written into the
  directory. With no commit, the directory is empty. A commit the ref
  doesn't reach fails the preparation as a missing commit
  (`../worker/hosted-runs.md`, 1.3). A chat's warm workspace has the
  directory reset to the commit at each turn, as its copy's tracked
  files are (`../copies/README.md`, 3, *Warm between turns*).
- **Writable** for the work's own runs (2), **read-only** for its
  changes' (5): smith refuses a write there as outside the run's
  writable directories.
- **Bounded:** regular files alone, at the top level: no link, no
  submodule, no directory; each named with at most 128 bytes, ending
  `.md`; each holding at most 65,536 bytes; at most 32 files and at most
  262,144 bytes in all. These are `.goal/`'s bounds
  (`../forge/goal-plan.md`, 3), checked by the same scan. A file that
  breaks one is refused at the save (4), naming it, in git's order of
  names, and why, `a work's documents hold regular Markdown files at
  their top level, within bounds: NAME: WHY`, WHY one of `.goal/`'s
  words.
- **The brief says so:** a line of the run's brief names the directory
  and what it is, by the work's kind, its words the engine's, never a
  charter's:
  - a goal's design writer, in place of the plan line of
    `../forge/goal-plan.md`, 2: `The goal's plan is its documents, the
    directory NAME in your workspace: Markdown files at its top level,
    at most 32, each at most 65,536 bytes and 262,144 in all, saved as
    you deliver and as each run ends, read by the goal's changes, and
    kept on the goal's record; they never land.`
  - a chat: `Your documents are the directory NAME in your workspace:
    your drafts and notes where the project's guide names no place for
    drafts, Markdown files at its top level, at most 32, each at most
    65,536 bytes and 262,144 in all, saved with your copy at each turn's
    end and as you deliver; they never land.`
  - a change's run (5): `Your goal's documents, its plan, are the
    read-only directory NAME in your workspace, at COMMIT as the goal
    saved them when this run started; a correction reaches you as
    news.`, COMMIT 12 hex digits.

## 4. Saved

- **When:** as each delivery is made, before its pushes, and as each
  run ends, whatever its end (a park, a finish, a failure, a cancel),
  at the run's step 7 save (`../worker/hosted-runs.md`, 1.2). A delivery
  whose only change is the documents is a delivery of them, answered as
  delivered (smith's `domain/run-delivery.md`, 1.2). A save whose files
  are the head's makes no commit and pushes nothing.
- **What:** a commit whose tree holds the directory's files at its root,
  its one parent the head the assignment named, none for the first, its
  author temper's identity for the run, its subject `Documents of task
  T, saved by run R as it delivered` or `… as it ended`.
- **Pushed** to the ref by the worker, under a lease: the ref at the
  expected head, or absent where it names none or where the work has no
  ref of its own yet, its head its source's commit (2), as a branch's
  push under its lease is (`../worker/checkouts-push.md`), the ref named
  in full.
- **Admitted** by the engine as any push is (`../forge/writes.md`, 2),
  for the work's own run alone, its attempt the work's live one, at the
  head the record keeps or at the run's own push not yet settled; any
  other is refused at admission. The ask carries the change the save
  makes: each file added, changed or removed, and their unified diff,
  cut at 16,384 bytes with the bytes cut counted.
- **Settled:** the record takes the pushed commit as its head once the
  push's write settles, and the save's outcome, its run and when. The
  engine never hears a push to a ref outside `refs/heads/` (9), so the
  worker tells it: as each documents push ends, at a delivery or as a
  run ends, and before the run asks any other push, it asks the engine
  with the push's outcome, and waits for that ask's answer, given once
  the decision settling it is committed. Each such ask names its save's
  phase, a delivery's or the run's end, and a delivery whose documents
  needed no push tells it too, `unchanged`, so a later save that doesn't
  fail is heard wherever it happens (`../copies/holdings.md`, 4); a
  run's-end push told before the run's ending report keeps the work's
  prior outcome until that report, where the save's news and its holding
  start in one decision. Both are members added with defaults to the
  worker's wire, an older worker's ask read as before. `landed` at the commit
  confirms the push's entry; `moved`, refused by its lease, refuses it;
  any other failure may still have reached the forge, so a fresh read of
  the ref's tip (skein's `forge/vocabulary.md`, 1.2, `Ref`) settles it,
  as a branch push's entries are settled once their attempt has
  answered (`../forge/writes.md`, 3): its entry is kept *sent* until
  that read, through restarts, and a tip without the commit, or none for
  a first save, refuses it. A lost attempt's documents push is
  *uncertain* and settled by such reads, as a branch's is; the two
  states keep the two rules apart, with nothing else stored. The engine
  admits no other push from an attempt whose documents push is
  admitted and not yet told, its words `its documents' save hasn't
  said how it ended`. Why the worker tells it: the order below needs the
  record's head before the delivery's next push, and a read after each
  push would cost a forge request and its wait where one exchange tells
  it; the read remains for a push whose end only the forge can show.
- **Failures,** each keeping the last saved commit, the ref unmoved:
  - *refused,* a file past the bounds (3): at a delivery, the whole
    delivery is refused before any of its pushes, its answer naming the
    file, so the agent fixes it and delivers again; as a run ends, kept
    in the directory alone;
  - *stale,* the ref not at the expected head, moved by something other
    than temper: no retry; the ref stays as it was put, and each later
    save is stale until a person puts it back at temper's head;
  - *failed,* the push or its preparation failing: tried again within
    the push's tries, as any.

  Each reaches the work: in a delivery's answer, or, as a run ends, as
  news kept for its next run, `Your documents weren't saved as run R
  ended: WHY. They stay at COMMIT; the edits since weren't kept.`, WHY
  the refusal's words, `their ref moved outside temper` or the push's
  failure, COMMIT 12 hex digits, or `They stay empty` where none was
  saved. The record keeps the outcome, and `task show` says it (8). Edits since the last save are on that worker alone,
  and the next run starts from the saved commit, as a copy's do
  (`../copies/README.md`, 3, *Saved*).
- **Held until saved again:** a run's end whose save fails after one that
  didn't also starts the work's holding `unsaved documents`, the news's
  words its line, settled by a later save that doesn't fail, or as it is
  heard where the save is stale (`../copies/holdings.md`, 2 to 4): so a
  failure whose news merged away is still heard, and a work that heard
  it and left it is reminded until it saves again or defers it.
- **Order with a delivery's other pushes:** the documents' push settles
  first, so a goal's change cut after a delivery, and an offer kept from
  one, find its documents' commit as the record's head.

## 5. Read by a goal's changes

- **Which runs:** each agent run on a change of a goal's: its
  producer's, a repair's, a resolution's and a review's.
- **At which commit:** the goal's record's head as the run is assigned.
  A run started after a correction reads it; a run already running reads
  the commit it started with. A goal with no head gives its changes' runs
  no directory and no line.
- **Read-only** (3): the change saves none of it, and its deliveries
  carry none of it.
- **A correction is news:** as a save of the goal's documents settles at
  a new head, each live agent task that has run on one of the goal's
  changes hears it, news that wakes it, through a subscription temper
  makes for it as its first such run is assigned
  (`../forge/topics.md`, 1.1), as a chat hears of its copy
  (`../copies/offers.md`, 5, *Told*). Its words:

  ```
  The goal's documents moved to C2 from C1: contracts.md changed, notes.md added. Your documents directory holds the commit its run started at; the change follows.

  --- a/contracts.md
  +++ b/contracts.md
  @@ -3,1 +3,1 @@
  ```

  C1 and C2 12 hex digits, the files in name order, each `added`,
  `changed` or `removed`, then a blank line and the diff the save's ask
  carried, a cut ending `[N bytes cut]`. A task that ended hears none.
  The pending change waits in its own row keyed by work and write order;
  the write ledger carries none.
  Each correction is its own news, naming its own commits; news of one
  subscription merges with its news still unread
  (`jig/docs/design/domain/tasks/messages.md`, 2), so a task that hadn't
  read one hears the newer alone, its `from` commit showing the gap.
  This is how a coordinator's corrected shape reaches its changes today,
  by its words, carried by code.
- **A change handed documents:** a change an accept starts for a way
  whose start is a change taking `documents` (`../copies/offers.md`,
  3.2) carries bytes parameter 23, `TASK:COMMIT`, the chat and its
  documents' commit the offer keeps, COMMIT 40 or 64 lowercase
  hexadecimal digits (`../forge/change/README.md`). Each agent run on it,
  its producer's, a repair's, a resolution's and a review's, is given
  that commit read-only from the chat's ref, as a goal's change's runs
  are given their goal's, with the line `The documents you were handed
  are the read-only directory NAME in your workspace, at COMMIT as task
  T saved them when it offered this work.`, COMMIT 12 hex digits. The
  commit never moves: no correction reaches the change, whose request
  is its words. A value in another form refuses the change's start as a
  malformed parameter.

## 6. An offer's documents

- **The offer keeps their commit:** a chat's delivery saves its
  documents first (4), so the offer kept from it holds the record's head
  as its **documents**, none where the chat has none, beside its commit
  of the copy, and its receipt binds both: the commit, the base, the
  documents' commit, the hook's identity and its outcome
  (`../copies/offers.md`, 2).
- **Checked with them beside it:** the `deliver` hook runs in the
  copy's checkout, the documents' directory beside it in the workspace
  (3), as the save of that delivery will push them.
- **Pinned by the work's ref:** the ref only moves forward, each save a
  child of the last, and nothing deletes it (7), so every commit an
  offer keeps stays reachable from it, with no ref of the offer's own.
- **Read by** `task show`, with the offer (8), and by the work an accept
  starts for a way that takes `documents` (2 and 5;
  `../copies/offers.md`, 3.2 and 3.3).

## 7. Kept

- **The ref stays** once its work ends, as a failed goal's branch is
  kept (`../forge/branches.md`, *Deleted as their tasks close*), until
  deleted by hand or by the deployment's retention; temper deletes none.
  So a work's versions stay readable after it.
- **Its last version is kept on the work's record:** as the work's
  release begins, code reads its documents at the record's head into its
  **kept documents**, the record `../forge/goal-plan.md`, 7 keeps for a
  goal's `.goal/`, named for any work now: its reading and its bounds,
  its `reading` and `kept` states, a restart taking `reading` up again,
  erased with the work's record in the decision that unnames its task
  (jig's `domain/connectors.md`, 3.4) and with its repository's release
  (`../../protocol/store.md`, 2). A work with no head keeps none. A goal
  of the build before keeps its `.goal/` there as before (10).
- **The documents' record** (2) goes with the kept one, at the same two
  moments.

## 8. Reads through `temper ctl`

The reads the pane and the work's page will draw
(`../../draft/one-door.md`, 3.3 and 8), each for a person who may read
the task, refused otherwise as `task show` refuses:

- **`temper ctl documents show TASK [--at COMMIT]`:** the documents at
  a version: each file's name, its bytes and its link on the forge (9),
  in name order, and the commit. Left out, the version is the record's
  head; a work whose documents are kept and whose ref no longer answers
  shows its kept copy, saying so. `--at` takes a commit the head
  contains, a full hash or at least 12 hex digits of one of `documents
  versions`' commits, matched against the history; another is refused, ``COMMIT is no version of task
  T's documents``. A work with none: `task T has no documents`.
- **`temper ctl documents versions TASK [--page N]`:** the ref's history
  from its head, newest first, 50 to a page: each commit, when it was
  saved and its subject (4). A work started at an offer's documents
  (2) reads its history from its head, its source's versions before
  its start among it, and while it has no ref of its own, its head is
  read from its source's ref.
- **`temper ctl documents change TASK FROM [TO]`:** the change between
  two versions, TO the head where left out: each file added, removed or
  changed, in name order, and their unified diff, computed by the client
  from the two versions as `documents show` reads them, by a line diff
  in skein's lib, the same the worker makes a save's diff with (4).
- **`temper ctl task show TASK`** on a goal or a chat adds a line: the
  documents' ref, head and last save with its outcome and when, or that
  the work has none; on a chat, each standing offer's documents' commit.
- **Read from the forge:** a version's files and the history are read
  from the home repository pinned to the commits, as a goal's kept plan
  is read (`../forge/goal-plan.md`, 7), the read answering once its
  forge reads are in, as `forge repositories` waits for its forge's
  (`../../client/ctl/areas-forges.md`, 1). A read that fails answers so,
  naming the forge's error; nothing is cached.
- **On the client's wire,** its version frozen, the reads added as
  requests and their answers as records, so a client of another layout
  is refused at the hello (`../../protocol/wires.md`, 9).

## 9. On the forges

What temper relies on, on GitHub and on Forgejo, and the stories that
check it (`../../testing/live-tier.md`, 2 and 3), written and compiled
while the plan is built and run after its landing:

- **Writing:** a push of a commit to `refs/temper/…` by git, under a
  lease, is accepted for an identity that may push to the repository's
  branches, creating the ref where it is absent, and moving it where its
  head is the one leased.
- **Fetching:** `git fetch` of the ref by its full name gets its tip and
  history; a plain clone and a fetch of branches get none of it.
- **Its tip read** by the forge's API by its full name (skein's
  `forge/vocabulary.md`, 1.2, `Ref`), the read that settles a push whose
  end only the forge can show (4).
- **No push event or CI:** a push there sets off none of the repository's
  workflows, and temper takes none of it for a branch's move: a push
  event naming a ref outside `refs/heads/` and `refs/tags/` reaching the
  engine is dropped, logged once, whichever forge sends it. A story
  holds that a workflow on every push runs for none of them, against a
  branch's push as its control.
- **A file's link by commit:** a document's file at a commit reachable
  only from such a ref opens on the forge by its hash, and its API
  answers its bytes: on GitHub
  `https://github.com/OWNER/REPO/blob/COMMIT/NAME`, on Forgejo
  `BASE/OWNER/REPO/src/commit/COMMIT/NAME`, BASE the forge's web address.
  temper's own view (8) is what a person reads either way.
- **The fakes behave so:** the fake forges and git hold such refs,
  pushed and fetched by git and read by `Ref`, and send no push event
  for them.

## 10. A goal's `.goal/`

- **New goals hold documents:** the making of a goal's branch no longer
  probes its base for `.goal` (`../forge/goal-plan.md`, 2); its hold
  records `documents`, so `.goal/` on g is ordinary content, landed as any
  file, and the brief's plan line is 3's.
- **A goal whose hold says `goal`,** made by the build before, keeps its
  plan in `.goal/` until it closes: its brief's line, the prepared
  landing, the check and the kept plan stay as
  `../forge/goal-plan.md` says, and it holds no documents. Nothing moves
  its `.goal/` into a ref: a commit on g taking the plan out breaks the
  catch-ups, repairs and reopened closes after it
  (`../forge/goal-plan.md`, 4, *Why a head of its own*).
- **A goal whose hold says `project` or `unrecorded`** holds documents,
  as a new goal does: its `.goal/`, if any, was ordinary content already.
- **The design delivery's bounds** on `.goal/` stay for any goal's
  design writer, as the worker isn't told whose `.goal/` is
  (`../forge/goal-plan.md`, 3).

## 11. Upgrades

- **The store:** the documents' record is a new family; `GoalPlan` is
  renamed for any work, its `goal` its `work`, each by its former name;
  `Hold`'s `dot_goal` gains `documents`, appended; an offer gains its
  documents' commit, none by default. No version moves. An older build
  refuses to open a store holding a documents' record or a `documents`
  hold: going back past this build takes the previous generation.
- **Workers:** the assignment's documents item is `droppable`: a run
  sent to a worker of the build before goes without them, its brief's
  line naming a directory it hasn't, and nothing saved, so a goal reaches
  an older worker as today. A chat's run waits for a worker of this
  build as before (`../copies/README.md`, 7). A save's outcome and its
  push's documents ride on members with defaults
  (`../../protocol/wires.md`, 5 and 6).
- **Clients:** the reads (8) are on the client's wire; the terminal and
  the web are rebuilt with them and draw nothing new.
- **Goals running** keep their holds: `goal` as 10 says, the others
  gaining documents at their next run.
- **dev.fabrig.ai** needs no step by hand: its goals gain documents with
  their next run, which its charters' words name only as the brief does,
  and no page changes.
- **A source, and parameter 23** (2 and 5): the documents' record gains
  its source, none by default, so a record of the build before reads as
  a work with its own ref or none; a change of the build before carries
  no parameter 23 and reads none. A run whose documents are read from a
  source fetches that ref as it fetches its own, so a worker of the
  build before prepares it as it prepares any.

## 12. Testing

Focused, with fuzzy where it says; the worker's checkout and domain
worlds, the forge's and the engine's worlds; real-git stories compiled.

- **The directory:** named past a repository taking `documents`;
  prepared empty, at the tip, at an older commit the tip reaches, and
  refused at one it doesn't; read-only refusing a write; a warm chat's
  reset to its commit.
- **Saving:** at a delivery and as a run ends; a delivery changing only
  documents delivered; nothing new making no commit; each bound refused,
  naming the file, a delivery refused whole; created where absent, moved
  at its head, stale where moved by hand, each told; the commit's tree,
  parent and subject; the ask's change and its cut.
- **Admission:** the work's live attempt at the record's head admitted;
  another task, another attempt, another head refused.
- **Changes:** a producer's, a repair's and a review's run given the
  goal's head read-only, with the line; a goal with none giving none; a
  correction's news to each live agent on the goal's changes, word for
  word, a cut patch, none to an ended task.
- **Offers:** an offer keeping the documents' commit and its receipt
  binding it; `task show` printing it.
- **Started at an offer's** (2 and 5): a work's record made with the
  offer's commit as its head and the chat's ref as its source; its
  first run prepared from the source, its first save a child pushed
  with the lease absent, making its ref and dropping the source;
  `documents versions` and `show` of such a work before and after its
  first save; a change carrying parameter 23 giving each of its agent
  runs the chat's commit read-only, with the line, and hearing no
  correction; a malformed parameter 23 refusing its start.
- **Kept:** at a goal's and a chat's release, read into the kept record
  within bounds, `reading` resumed after a restart, erased with the
  record; a work with no head keeping none; the ref left.
- **Reads:** `documents show` at the head, at a version, of a kept work
  whose ref is gone, a commit that is no version refused, a work with
  none; `documents versions` paged; `documents change` between two, a
  file added, removed and changed; a person who may not read refused.
- **The forges:** the fakes' refs pushed, fetched and sending no event;
  a push event outside `refs/heads/` dropped; the live stories on the
  owned Forgejo and on github.com, compiled.
- **`.goal/`:** a new goal recording `documents` with no probe, its
  brief's line, `.goal/` landing as content; a `goal` hold's goal landing
  by its prepared head as before.
- **A story** in the world of `../copies/README.md`, 8, *A story*: a
  goal's designer writes a contracts file in the goal's documents (3)
  and delivers; a change's run reads it; the coordinator corrects it and
  the running change hears the news; the change's next run reads the
  correction; the goal closes and its documents are kept; and a chat
  saving documents with its copy and offering with them.
- **Fuzzy:** saves, deliveries, stale moves, run ends, restarts and
  releases in any order: the record's head is always a commit temper's
  save pushed and the ref holds, and no save pushes a tree past the
  bounds.

## 13. Later

- **Showing them:** the pane and the work's page, from the reads of 8
  (`../../draft/one-door.execution.md`, C5 and C6).
- **Retention:** a deployment's rule for deleting a work's ref once its
  record is erased, and deleting by a push where a forge's API deletes
  only branches.
- **`.goal/`'s mechanism goes** once dev.fabrig.ai runs this build and no
  goal whose hold says `goal` is live: the prepared landing, the check's
  `.goal/` part and the design delivery's `.goal/` bounds.
- **Published to the forge,** as `../../draft/one-door.md`, 13 says.

## 14. Open questions

None.
