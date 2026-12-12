# A chat's exits, its offers, and accepting one

Provisional, 2026-11-29, revised 2026-11-30, and 2026-12-02 for an
offer's heading, a milestone's `takes`, and an offer made whether or not
the copy changed, its answer naming it, from `../../draft/archive/pair.md`, sections 3.4 to
3.7 (`../../draft/archive/pair.execution.md`, P1), and `../../draft/one-door.md`,
4.1 to 4.3 and 5 (`../../draft/one-door.execution.md`, C1 and C3);
revised 2026-12-04 from `../../draft/land-first.md`, 4 to 7, for a
delegate exit that lands first.
What a chat (`README.md`) offers when it delivers, and for which of its
exits; how its person accepts an offer, by code, with no agent turn; how
the change a landing exit opens is repaired while the chat is open; how
the copy moves onto the base once that change lands; and how accepting a
delegate exit starts its way's work beneath the chat, a milestone's
goals among it, once what it lands first has landed. The change a landing exit opens is temper's change
procedure (`../forge/change/README.md`), started as a handed change of that way (`../forge/change/opened.md`); a delegate exit's work is its way's
(`../ways/README.md`), started as a work beneath the chat (jig's
`domain/tasks/recipes.md`, 3).

## 1. In one page

- **Its exits** (2): the ways the project's newest revision offers that
  have `takes`, in `offer`'s order; the stock's is `land`.
- **A passing delivery is an offer for one exit** (2): `deliver { title,
  body, way }`, naming the way to take it; checked by the
  `deliver` hook in the agent's turn, pinned in the offer ref, its
  receipt bound to it, and kept by the host with a number, its way, the
  recipe it was read at, a prompt computed by code, and its words. It
  offers whether or not the copy changed; one the same as its exit's
  standing offer makes none; its answer names the offer, or says why
  none was made.
- **Accepting is its person's act** (3): `temper ctl task accept TASK
  OFFER --budget B --key K`. Code checks the offer is the newest for
  its way, stands, and was offered at the way the project offers now.
  For a landing exit (3.1) it runs the `finish` hook only where it is
  another hook (4), and opens a change of the person's own from exactly
  that commit into the base, funded apart; the queue lands it. For a
  delegate exit (3.2) it starts the way's work beneath the chat, the
  chat its requester and the person its funder, with what the way takes:
  the offer's words, the chat's documents, a branch at its commit.
- **A milestone's goals** (2.1, 3.3) are the chat's goals file, `<documents>/goals.md`, kept on
  its offer and shown in its prompt; accepting makes the milestone, its
  goals and its whole at once.
- **One change of its own in flight** (3): an offer landing through
  another way waits until that change ends; one of its own way may update it; a delegate
  exit's is accepted meanwhile, its work starting once that change has
  landed.
- **A delegate exit taking `diff`** (3.4) lands the offer's commit
  first, as a change of the project's landing exit, and starts its work
  once that has landed, in one accept: its offer keeps the landing
  exit's recipe beside its own, and its prompt opens with what lands
  first.
- **Its repairs are the copy's** while the chat is open (5): a red CI or
  a review asking for changes holds the change for the chat, asks the
  person once, and their yes wakes the agent. A landing gate's failure
  blamed on the change wakes the chat without asking the person. The
  repair's offer still needs acceptance and updates the change only at
  the head the repair started from.
- **After it lands** (6), the copy's work since the landed offer is
  replayed onto the new base at the chat's next turn, and the offers
  made before are retired.

## 2. An offer

- **Its exits:** the ways the project's newest good revision offers that
  have `takes` (`../../protocol/way-file.md`, 4.4), in `offer`'s order,
  each with its name, its kind, landing or delegate, its headline, its
  line and its `takes`, read by one function of the ways' reader for
  the chat's brief (`README.md`, 4), its deliveries and its reads
  (`README.md`, 6). A project whose ways offer none gives its chat no
  exit.
- **`deliver { title, body, way }`,** smith's, in the agent's turn,
  `way` optional on the tool (smith's `protocol/charter.md`, 2.1) but
  required for a chat. Left out, ``deliver: name a way: land, goal,
  milestone, change``, the chat's exits in `offer` order. Refuse before
  publishing the copy, documents or offer; no number is reserved and no
  standing offer is displaced (`../../draft/ways-only.md`, 4.5). The
  `deliver` hook checks the checkout, a refusal going back to the agent
  with its output's tail (smith's `domain/run-delivery.md`, 1.1), so it
  fixes and delivers again before its person hears of anything.
- **Passing,** the host commits the tree and pushes it to the copy, then
  pushes the same commit to the offer, each under its lease (`README.md`,
  2). A delivery offers whether or not the tree changed: a tree
  unchanged since the copy's checkout, its last save or its last
  delivery is checked and offered at the copy's head, with no new commit
  (`../worker/checkouts-push.md`, 3, for a copy's hold), its offer's
  push moving nothing where the offer ref holds that commit already, as
  a fresh copy's does, made at the base (`README.md`, 2), or as another
  exit's offer at the same commit left it. So a milestone delivered with
  no code changed, one naming another exit than the newest offer's, and
  one whose documents alone changed each offer. The copy, as a delivery
  directory, is delivered unchanged for that reason (smith's
  `domain/run-delivery.md`, 1.2).
- **The same offer again makes none:** at admission, where the standing
  offer of the delivery's exit has the delivery's commit and the
  documents' commit the delivery would pin (*Pinned, then kept*), the
  engine admits no write and answers with that offer; the host pushes
  nothing to the offer, and the delivery answers nothing, saying which
  offer stands (*Its answer*). An exit's offer that is no longer
  standing, accepted, superseded or retired, is no such match.
- **What the worker reads in the checked tree,** reported with the
  delivery: the finish hook's relation, `same` where
  `.temper/hooks/finish` is a link to `deliver` by the hooks' link rule;
  `none` where the checkout has no `.temper/hooks/` or it holds no
  `finish` (`../../protocol/hooks.md`, section 5); `other`
  otherwise, a file of its own, though its bytes be `deliver`'s
  ([../../draft/hooks.md](../../draft/hooks.md), 3.1); and the `deliver`
  hook's identity, the object id of `.temper/hooks/deliver` in the
  offered commit's tree, or none where the tree holds none.
- **How the host hears it:** the offer's push is admitted as any push
  is (`../forge/writes.md`, 2), its ask carrying the delivery's title,
  body and way, as the agent gave it or none, the finish relation and
  the hook's identity, which only the worker's checked path sends; the
  engine admits a push to the offer with them alone, and from the
  chat's attempt alone, its expected head the commit itself among them.
  The admission answers the worker with the offer: its number and its
  way, the named exit; and whether it is admitted, to be pushed, or the
  standing one the delivery matches (*The same offer again*).
- **Its exit, at admission:** check the named way against the project's
  latest good exits before admitting the push. An unknown name:
  ``way `ship` isn't one of this chat's exits; its exits: land``; an
  unread `.temper/` is refused as unread. A gathering's goals are
  checked there too (2.1). Never select an exit by its executor, what
  it takes, or a previous chat record's shape.

- **Pinned, then kept:** the offer ref holds the offer's commit before
  the offer is kept, and the offer is kept as that push's write settles
  at the commit, dropped where it doesn't, so nothing is offered whose
  commit isn't pinned and checked. Every offer's push sets the offer ref
  to its commit, whatever its exit, moving nothing where the ref holds
  it already, and settles at it all the same, so the ref holds the
  newest offer's commit;
  an older standing offer's commit stays pinned by the copy, which moves
  only forward, each save and delivery a child of its head, until a
  replay (6), which retires every standing offer first. Nothing reads
  the offer ref at an accept: a landing exit's change keeps the offer's
  commit (3.1, step 5), and a delegate exit's work takes the commit the
  offer keeps.
  The documents commit waits in a row keyed by the offer ref and write order
  until the push settles.
- **Its number, at admission:** the engine takes the copy's next number
  as it admits the offer's push, and the admitted write keeps it; the
  offer is kept under it as that write settles, so the delivery's answer
  names it before then. A number whose push doesn't settle at its commit
  goes unused: numbers rise and may skip one, never repeat. An offer made
  again by code (3.1, step 2) takes the next as it is kept.
- **The host keeps it** on the copy's record, numbered from 1 per copy:
  its commit; the copy's base it was checked against; its documents'
  commit, the chat's documents as that delivery saved them, none where it
  has none (`../documents/README.md`, 6); its **receipt**,
  the finish hook's relation, the `deliver` hook's identity and its
  outcome, passed, since only a passing check makes an offer, binding
  the commit, the base and the documents' commit; its
  **way**, and the repository revision its exit was read at; its
  **recipe**: for a landing exit, the exit's start recipe as the
  resolution writes it, the change text (`../../protocol/way-reader.md`,
  1.1), and that recipe's `budget` where it sets one; for a delegate
  exit, the digest of the work's recipes as the resolution writes them
  (`../ways/README.md`, 4), and what the prompt says it may spend; its
  **landing**, for a delegate exit taking `diff` offered at a commit
  that is not the copy's base: the project's landing exit
  (`../../protocol/way-file.md`, 4.4), its name, its start recipe's
  change text and that recipe's `budget` where it sets one, as that
  exit's own offer keeps them (3.4), none otherwise; its
  **goals**, for an exit whose start is a gathering (2.1); its
  **prompt** (below); the change it
  repairs and the head that repair started from, where it was made in a
  repair's turn (5); its words, the title and the description, as the
  delivery gave them; and its state: standing, superseded by a newer
  number, landed (3.1), starting or started, naming the work it started
  (3.2), or retired (6).
- **One standing offer per exit:** a newer delivery for the same exit
  supersedes it, and offers for different exits stand side by side;
  edits after an offer are saved to the copy (`README.md`, 3), and the
  offer stands for its commit. The record keeps each exit's newest offer
  whole, at most one per way `offer` names, and, for each older offer
  within the copy's last 256, its number and its way, so that an accept
  of it is refused naming its way's newest (3.1, step 1).
- **Its answer** to the agent, smith's (smith's `domain/run-delivery.md`,
  1.2), says what it offered, so that the agent never tells its person of
  an offer that doesn't stand; N is the offer's number, W its way, HEX
  its commit as a receipt prints one:
  - **delivered:** the copy's receipt names the offer before its
    closing words, ``pushed HEX to branch BRANCH; offer N, way `W`; your
    checkout stays detached, as expected`` where the copy moved, and
    ``offer N, way `W`, at HEX; your checkout stays detached, as
    expected`` where it didn't; the documents' receipt is as before;
  - **nothing,** for the same offer again, with the host's words
    ``offer N, way `W`, already stands at HEX with these documents:
    nothing new was offered``;
  - **refused** or **failed,** as before, its words saying why; no offer
    was made.

  A receipt or
  words past smith's bound of 512 bytes drop the branch first, as a
  receipt does today.
- **Its prompt,** computed by code as the offer is kept, never written
  by the agent, and drawn as kept: what the work waits for, and never a
  question, since a client heads the offer with its way's headline and
  its title (*What its person reads*), so that two delegate exits, the
  stock `change` and a project's own, read apart. For a milestone,
  `Its goals: ` and each goal's name in the file's
  order, with `, after ` and the names its `After:` gives joined by ` and
  `, the goals joined by `; ` and ended by `.`, then a space; then where the work lands
  and what that waits for: `It lands ` where the recipe that lands into
  the base is the start itself (a landing exit's change, a change, or a
  start holding a branch into the base), `Each goal lands ` where it is
  the gathering's `gathers` recipe, `Its changes land ` where it is the
  change recipe an agent start's `delegates` names first, or `It lands
  nothing by itself.` where none lands into the base; and, for the first
  three, what that recipe's resolved criteria wait for, joined by `, ` in
  this order:
  `after CI` where `ci`, `once up to date` where `up_to_date`, `after its
  review` or `after its N reviews` for the blocking gates of the change
  text that no rule alone adds, and `after N approvals` for each
  approval, `after 1 approval` for one; `at once` where none; then `.`;
  then, while budgets are on as the offer is kept (jig's
  `domain/authority-budgets.md`, 2), where the start recipe sets a
  budget, ` It may spend up to AMOUNT.`, and for a milestone, the sum of
  its goals' budgets (2.1), AMOUNT printed as `temper ctl` prints a
  budget; off, no exit's prompt names spend, the offer keeping its
  figures all the same (*The host keeps it*). The stock `land`'s:
  `It lands after CI, once up to date.`, and with a start's budget of 5, on,
  `It lands after CI, once up to date. It may spend up to 5.00.`; the
  stock `change`'s: `It lands after CI, once up to date, after its
  review.`; the stock Milestone's, on, with three goals: `Its
  goals: shape; reads, after shape; pages, after shape and reads. Each
  goal lands after CI, once up to date. It may spend up to 60.` An
  offer with a landing (3.4) opens with `First this lands `, the landing
  exit's waits as its own prompt gives them, and `; then the work
  starts. `, then the way's own: `First this lands after CI, once up to
  date; then the work starts. Its goals: shape; reads, after shape;
  pages, after shape and reads. Each goal lands after CI, once up to
  date. It may spend up to 60.` The floor's rules,
  which may add waits by the paths a change touches, are the change's
  to compute when it starts, not the prompt's.
- **What its person reads** (`README.md`, 6): its number, its way, its
  commit, its title cut at 60 characters, how many saves came after it,
  its prompt, and, for a milestone, each goal's name, title, waits and
  budget.
- **Headed by its way:** a client draws an offer under its way's
  headline, the `ChatExit` of the chat's exits naming its way, and its
  title, then its prompt; an offer whose way no exit names now is headed by its title alone. `temper ctl task show`
  heads each so (`README.md`, 6), and the terminal's and the browser's
  offers, when their frames come (`../../draft/one-door.md`, 8), draw the
  headline where a question stood.

### 2.1 A milestone's goals

An exit whose start is a gathering makes a milestone and its goals at
the accept (3.3), the goals as the chat cut them
(`../../draft/one-door.md`, 5): a file of the chat's documents
(`../documents/README.md`, 3), `<documents>/goals.md`, its **goals
file**, `<documents>` the directory's name in the run's workspace, read by one reader of
temper's ways crate.

```
# Goals

## shape: The store's new shape
Budget: 20

Rewrite the store to the shape the draft names.

## reads: Reads of the new shape
After: shape
Budget: 20

The reads the pages draw.
```

- **Its form:** UTF-8, at most 16,384 bytes. Lines before the first
  goal's heading are its own words, never read. A goal is a heading
  line `## NAME: TITLE`, NAME a name as a way's tasks' are
  (`../../protocol/temper-dir.md`, 4), unique in the file, TITLE 1 to
  120 bytes with no control character; then, on the lines straight
  after it, in either order and each at most once, `After: NAME, NAME`,
  1 to 16 names of goals before it in the file, none twice, and `Budget:
  AMOUNT`, an amount as a start's `--budget` takes it
  (`../../client/ctl/areas-goals.md`); then its words, every line up to
  the next goal's heading, blank lines at either end dropped, at most
  4,096 bytes. 1 to 16 goals.
- **Its faults,** the first in line order, each `<documents>/goals.md:LINE: WHY`:
  ``<documents>/goals.md:1: holds no goal; a goal begins with a line `## NAME:
  TITLE` ``, a heading of another form, a name twice, ``<documents>/goals.md:9:
  `After:` names `pages`, which no goal before this one is``, a budget
  that isn't an amount, a seventeenth goal, a bound passed.
- **Read at each delivery** by the worker, from the documents directory
  as that delivery saves it (`../documents/README.md`, 4), where it
  holds the goals file: the goals, or the first fault, ride on the offer
  push's ask beside the finish relation (2, *How the host hears it*).
  The chat's assignment carries what an older worker's layout can't
  keep, so its run waits for a worker that reads them
  (`README.md`, 7).
- **Checked at admission,** for an exit whose start is a gathering
  alone, after its exit is read (2, *Its exit, at admission*): no
  goals file, ``way `milestone` makes its goals from
  <documents>/goals.md, which you haven't written``; its fault, as the reader gives
  it; a goal with no `Budget:` where the way's `gathers` recipe sets no
  budget, while budgets are on as the delivery is admitted,
  ``<documents>/goals.md:4: goal `reads` gives no `Budget:`, and way
  `milestone` sets none for its goals``, such a goal being kept with
  none while off, budget 0 and no budget line; and a title past 60 characters,
  since it is the milestone's name (`../milestones.md`, 3), ``way
  `milestone` names its milestone by your title, at most 60 characters;
  yours has 72``. Each is refused, nothing pushed to the offer, the
  refusal reaching the agent as the delivery's does. For any other exit
  the goals are not read.
- **Kept on the offer** whole, each goal's name, title, waits, budget,
  the line its budget came from (its own or the recipe's), and words.

## 3. Accepting an offer

`temper ctl task accept TASK OFFER --budget B --key K`, Land this's
`task land` renamed, sent as the client wire's keyed `AcceptOffer` (8).
The engine decides it with no agent turn: in one step for a landing
exit (3.1) and a delegate exit (3.2), and in one step per act for a
milestone (3.3) and an offer that lands first (3.4).

### 3.1 Refusals, and a landing exit

1. **Refusals, in order, nothing made:** a task that isn't a chat, or
   has ended, its close begun counting so (`README.md`, 5); a sender who isn't its requester; an offer it has never
   made; one superseded, naming the newest of its way; one retired,
   saying its base moved; one accepted, by the copy's latest change: live,
   naming it; landed; or none, having ended unlanded; one starting or started, naming
   its work, ``offer 5 started task 812``; for a landing exit, or an
   offer that lands first through one (3.4), while a change of the
   chat's in **another way** is live, name it:
   ``task N's change C is still landing``. A repair cannot switch ways.
   Compare the name with the way kept by the live change, not with the
   latest standing offer. Same-way updates still check the change's head
   and may not race an update already in flight (5).
   Then check the stored name against the current exits. **No longer
   offered:** ``way `land` is no longer an exit in acme; its exits:
   ship``; list today's exits in offer order. The chat delivers again;
   make no offer for a replacement way. **Changed but still offered:**
   changed start recipe, work recipes' digest or spend, or an offer's
   landing (3.4), not a revision bump alone: ``way `land` changed at revision 14 since offer 3 was
   made at revision 12``. Then, for a milestone while budgets are on,
   its first goal kept with none (2.1) where its `gathers` recipe sets
   no budget: ``offer 6's goal `reads` has no budget: it was offered
   while budgets were off; the chat delivers it again``, the chat told
   (5, *Told*); then a budget below its goals' sum: ``offer 6's goals
   need 60; --budget gives 40``. A replay
   gets the first answer (jig's `domain/people/acts.md`, 1).
2. **Offered again, by code:** when the named way changed but is still
   offered, read its recipe and prompt afresh and offer the same checked
   commit in **that way**, keeping its base, documents, goals and
   receipt. Name the new number: ``…; offer 4 stands for the same
   commit``. Nothing is pushed. The one carry-over: a stored delegate
   `hand-it-over` whose name is gone may reoffer in `change` if it is
   offered as a delegate exit (`../../draft/ways-only.md`, 3.2 and 4.5),
   until dev.fabrig.ai has passed the rename. Both refusals reach the
   chat as news kept for its next turn (5, *Told*).
3. **A new offer in the live change's way** updates that change at its
   held head (5), and the answer names it. It makes no second task and
   spends no second opening budget.
4. **Otherwise a landing exit starts its handed change**
   (`../forge/change/opened.md`, 3): the person its requester and funder,
   funded by `--budget`, reserved from the person's pool. It keeps the
   way's resolved recipes, with the destination, landing and gates the
   recipe asks for under the floor (`../ways/README.md`, 7). Its title is the
   offer's title and its body the offer's description. The new work's words
   are the title, a blank line, then the description; work already started
   keeps its stored words. Its source (parameter 19) is the offer ref at the
   offer's commit, and its link to the chat is parameter 20
   (`../forge/change/opened.md`, 3.1). jig's refusals of the creation come
   back whole, as a work start's do.
5. **Taking, for a handed change,** keeps the offer's commit at once,
   reading no ref, so a delivery that moves the offer meanwhile changes
   nothing of it; where the offer's finish relation is `other` it runs
   the finish job first (4), and makes its own branch at that commit once
   the job passes. A refusal ends the change failed, its words the
   hook's tail, and the chat hears it (5, *Told*).
6. **The queue lands it,** as any change, under the floor and the work's
   own rule; its proof and gates hold for whatever candidate the queue
   makes of it.

- **Linked:** the copy's record names the change and the offer it
  landed; the offer is landed. The answer names the change.
- **Keyed and never twice:** an accepted offer is landed, and a second
  accept of it refused (1); the key's record answers a replay, after an
  engine's restart too.
- **No fence.** Nothing here waits for the chat's turn or stops one: the
  change takes a commit, not a ref, the finish job checks that commit,
  and the copy's own refs are written by its chat alone (`README.md`,
  2); a newer offer, a replay and a close each refuse in step 1. A turn
  running meanwhile changes nothing of what lands
  (`../../draft/archive/pair.status.md`, *Design departs*).

### 3.2 A delegate exit

After 3.1's refusals, an offer for a delegate exit starts its way's
work beneath the chat, in the step that admits it
(`../../draft/one-door.md`, 4.3 and 5):

- **Its work** is made from the way's recipes, resolved at the project's
  newest good revision as a start of the person's own is
  (`../ways/README.md`, 4), the digest the offer keeps, by one act of
  the person's that the host makes for them: a party's `Delegate`
  beneath the chat, through the application's part, its one member the
  way's `start` recipe filled as 2 and 6 of `../ways/README.md` fill a
  start's and carrying the work's recipes, a **work started beneath the
  chat** (jig's `domain/tasks/recipes.md`, 3). No agent's tool reaches
  it, the chat's included.
- **Requested by the chat, funded by the person:** its requester is the
  chat, so its results and questions reach the chat; its funder is the
  person, `--budget` reserved from their pool in the step that admits
  it, what is left at its end going back there; the chat's budget pays
  none of it. Its authority is checked live, against the person's
  project role and the project's policy, as a start of their own is,
  and never against the chat's, which allows no task beneath it (jig's
  `domain/authority-checks.md`, 1.4). jig's refusals of the creation
  come back whole, as a start's do, and make nothing.
- **What `takes` gives it** (`../../protocol/way-file.md`, 4.4):
  - *words:* its spec's words, the offer's title, then a blank line and
    the description; a way without `words` gets the title alone;
  - *documents:* where the offer keeps a documents commit, an agent
    start's own documents start at it, and a change start's agents read
    it read-only, by parameter 23 (`../documents/README.md`, 2 and 5);
    an offer with none gives none;
  - *branch:* the start's branch is made at the offer's commit, not at
    its base's tip, its base still the repository's landing branch, so
    it catches up as any branch does (`../forge/branches.md`, 1);
  - *diff:* the offer's commit lands first, through the project's
    landing exit (3.4);
  - its repository, always the copy's.
- **After the chat's own change:** where a change of the chat's is live
  at the accept, the start depends on it, so the work starts once that
  change has landed; an offer that lands first depends on the change
  its accept opens or finds (3.4). So a draft the project's guide keeps in the
  repository, offered for the landing exit, lands before the work that
  cites it (`../../draft/one-door.md`, 3.3). That change failing or
  closed holds the work, as a goal waiting on a failed one is held
  (`../milestones.md`, 4).
- **Linked:** the offer is started, naming the work's root; the copy's
  record lists, for each offer it started, the work's root, for `task
  show`. The answer names it, `started: task 812`, and, where it waits,
  `, once change 790 lands`.
- **Keyed and never twice,** as 3.1: a started offer is refused (3.1,
  step 1), and the key's record answers a replay, after a restart too.
- **No fence,** as 3.1: the work takes the commit and the documents'
  commit the offer keeps, never a ref.
- **Its life:** its questions wait with the chat for its person, as a
  chat's delegates' do (jig's `domain/people/README.md`, 5); closing the
  chat moves it to the person (`README.md`, 5).

### 3.3 A milestone

An exit whose start is a gathering (`../milestones.md`) makes the
milestone, its goals and its whole in one accept, by three acts of the
person's that the host makes in order, each a step of its own:

1. **The milestone,** as 3.2: the gathering beneath the chat, funded by
   `--budget`, its name the offer's title and, where its way takes
   `words`, its words the description; a way without `words` gives it
   the title alone (`../milestones.md`, 3).
2. **Its goals,** each of 2.1 in the file's order, one party's
   `Delegate` beneath the milestone from its `gathers` recipe, as `goal
   start --milestone` makes one (`../milestones.md`, 4): its words its
   title, then a blank line and its words; its budget as kept (2.1), 0
   for one kept with none, which jig admits while off; its dependencies the goals its `After:` names, as made,
   and the chat's live change where 3.2 found one or 3.4 opened it; its documents
   starting at the offer's documents commit where its way takes
   `documents`, as a goal started by hand where it doesn't. The goals are the goals
   file's (2.1) whatever `takes` says: it is how the chat cuts them.
3. **Whole,** jig's `Conclude` (`../milestones.md`, 6).

- **Resumed, not repeated:** each act is keyed by the accept's key and
  its place, and the copy's record keeps the accept's progress, the
  offer starting, its key, its landing change (3.4), the milestone and
  each goal made so far, so a
  restart between two acts goes on at the next, and a replay of the
  accept answers its first answer.
- **A refusal after the milestone is made** cancels the milestone, its
  tree with it, its reason ``offer 6's goal `reads` was refused: WHY``,
  and the accept answers that refusal, WHY jig's; the offer stands
  again, so its person may accept it with what it lacked.
- **The answer,** once whole: `started: milestone 812, goals 813 814
  815`, with 3.2's wait where there is one.
- **Its goals ask the chat,** their questions passing the milestone to
  it and waiting with it for its person (jig's
  `domain/tasks/gatherings.md`, 4; `../milestones.md`, 5).

### 3.4 A delegate exit that lands first

An offer with a landing (2), a delegate exit's taking `diff` made at a
commit that is not the copy's base, lands that commit through the
project's landing exit (`../../protocol/way-file.md`, 4.4), then starts
its way's work once it has landed, in one accept
(`../../draft/land-first.md`, 5 and 6). One made at the copy's base
keeps none, lands nothing first, and is accepted as 3.2 or 3.3 says. Its
steps, each keyed by the accept's key and its place, kept in the
accept's progress as a milestone's acts are (3.3, *Resumed, not
repeated*):

1. **Refusals,** nothing made: 3.1, step 1's, for the way and its
   landing both. Where only the landing changed, the refusal names the
   landing exit's way, ``way `land` changed at revision 14 since offer 3
   was made at revision 12``, and the same commit is offered again in
   the offer's way, its landing and prompt read afresh (3.1, step 2).
2. **The landing change,** the landing exit's, kept in the accept's
   progress once opened or found:
   - no change of the chat's live: 3.1's steps 4 to 6 open the person's
     handed change from the offer's commit;
   - the chat's live change opened from this offer, its record's change
     naming it: nothing more is made, and the work waits on it;
   - another live change of the chat's in the landing exit's way: the
     offer updates it at its held head where it is that change's
     repair's offer (3.1, step 3; 5), and is refused as 3.1, step 1
     refuses a same-way update otherwise;
   - a live change of another way: refused, ``task N's change C is
     still landing``.
3. **The work:** 3.2's start, or 3.3's acts for a gathering, the landing
   change its dependency as 3.2, *After the chat's own change* and 3.3,
   step 2 make a live change of the chat's; its words and documents as
   its way takes them. Its exit is resolved afresh here, as step 1
   checks it: the progress keeps no resolved recipes, which would make
   a copy's record megabytes larger.

- **Funded** (the user, 2026-12-04): `--budget` funds the work alone, as
  3.2 and 3.3 say, and 3.1's budget refusal counts the work's goals
  alone. The landing change takes the landing exit's start budget where
  its recipe sets one, and none otherwise, so the accept takes no second
  amount; only its resolutions and repairs spend, and past its bounds it
  is held for the person (`../forge/change/opened.md`, 3 and 5).
- **A refusal of the work** after the change is opened, jig's or a
  goal's, leaves the change as accepting the landing exit would have,
  linked to the chat, and the offer stands again, as a milestone's
  refused goal leaves it (3.3); a new accept finds the change live and
  waits on it (step 2).
- **Linked:** the copy's record names the change, opened from this
  offer, and the offer is started, naming the work's root (3.2). The
  answer names both, `started: task 812, once change 790 lands`, or for
  a milestone `started: milestone 812, goals 813 814 815, once change
  790 lands`.
- **While it lands:** the change's repairs are the copy's while the chat
  is open (5), their offers the landing exit's; the work waits, and is
  held where the change fails or closes (3.2). Landed, the copy is
  replayed and its standing offers retire (6); the started offer isn't
  one, so its work goes on, from the base's tip, the commit on it.
- **Keyed and never twice,** as 3.1: a started offer is refused (3.1,
  step 1); a restart between two steps goes on at the next, and a replay
  of the accept answers its first answer.

## 4. The finish job

A worker job of temper's, kind 5, placed only on a worker that declares
it (`../worker/jobs.md`):

- **Its checkout:** the copy's repository at the offer's commit exactly,
  with `refs/temper/landing` pinned at the offer's base, as a
  delivery's check has it (smith's `domain/run-delivery.md`, 1.1).
- **What it runs:** where asked, `.temper/hooks/finish` of that tree,
  given and bounded as a `finish` hook is ([../../draft/hooks.md](../../draft/hooks.md), 3.1 and 3.4):
  no credential, its timeout from the tree's `.temper/hooks/config.toml`
  within the hooks' ceiling, the deployment's `forge.hook_timeout_max_ms`. Exit 0 passes; any other refuses, with
  its output's tail. A run that leaves a tracked file changed is refused,
  naming it.
- **What it pushes:** for an update (5), on a pass, the offer's commit to
  the change's branch under its lease at the head the repair started
  from. The finish assignment carries that lease instead of asking for
  ordinary push admission. For an opening it pushes nothing, since the
  change makes its own branch (3).
- **Its answer:** passed, with the push's receipt where it pushed;
  refused, with the tail; stale, the change's branch not at the expected
  head; or failed, tried again within its tries, as a job is. A job that
  fails past its tries holds the change, its words saying why.

## 5. The open change's repairs

- **A failed landing gate:** when a landing hands the change an attributed
  repair (`../landing-proof.md`, 2.3), the live linked chat wakes and the
  change waits unheld. A runner fault is not an attributed failure.
  The change keeps the account at handoff, before the receipt can be
  evicted. The brief names the gate, run and link, failed jobs with log
  pins, and reported tests within its bounds. The commit actually checked
  is not the change's repair head. Repeated hands and restart don't start
  a new holding. The failed landing lets the member go before an accepted
  repair takes its writer.
- **Other repairs:** a red CI blamed on the change or a counted review
  asking for changes (`../forge/change/repairs.md`, 1) holds it for the
  copy: `2 checks failed at 1a2b3c4: task T repairs it`. The person is asked
  once per hold, while no turn runs (jig's `domain/tasks/proposals.md`, 3).
  Other holds and resolutions keep their own rules.
- **Told:** the copy's topic (`../forge/topics.md`) keeps news for its
  chat's next turn: its change waiting for repair, held, refused by the
  finish job, landed or ended; a replay conflict; a refused, failed or
  stale save (`README.md`, 3); an accept refused for its way or for a goal
  with no budget (3). News is quiet except for the yes below. The landing
  repair's holding itself wakes the chat.
- **The yes:** the person's words wake the chat with the news in its inbox.
  Or the person releases a held change: it now waits unheld for the chat,
  with waking news `Person N asks you to repair change C at HEAD: WHAT`.
  Both that release and an attributed landing failure start a durable
  `repair of change C` holding (`holdings.md`, 2 to 4), so a repair whose
  news merged away is still heard, reminded and, unheard, signalled again.
- **A repair's turn** merges the change's head into the copy, leaving a
  conflict for the agent as a merge start does (smith's
  `domain/run-delivery.md`, 1.3). Deliveries offer a repair of that change
  from that head, for the exit that opened it.
- **Accepted** (3, step 3), the repair waits for other writers and for the
  change to leave the queue. The finish job (4) runs the hook for `other`
  and pushes the offered commit under the lease at the repair's starting
  head. With a matching push receipt, the change takes the new head,
  drops stale evidence and is gated again. An unchanged head owes one
  fresh run of its failed gate (`../landing-regate.md`, 3). A refusal holds it for the
  copy with the hook's tail; a stale push holds it saying the change
  moved. The next repair starts at the new head.
- **Closing the chat** gives a waiting change back to temper. The saved
  failure remains a repair if a fresh read finds the same head; a moved
  head is judged afresh. An enrolled finish job settles before another
  writer starts. **Closing the change** ends its repairs, and the chat
  may offer again.

## 6. After it lands

- **The offers retire:** as the change lands, every standing offer of
  the copy, all made against the old base, is retired; the next needs a
  fresh delivery.
- **The copy moves at the next turn:** the chat's next turn starts
  with a replay: the copy's commits after the last offer the change
  landed, merge commits dropped, replayed in order onto the landing
  branch's head the record took as the change landed, an exact commit,
  not merged, so that what a repair dropped or a squash rewrote doesn't
  come back. With none after it, the copy is that commit. As it
  prepares, the worker pushes the replayed copy under its lease at the
  copy's head, the one push temper forces, admitted as a replay's alone,
  on a ref its chat alone writes and no one builds on
  (`../../README.md`, 5), and the copy's record takes that commit as its
  base once the write settles.
- **A conflict** keeps the old copy and its base: the turn starts from
  it, the run's answer names the files, and the replay is not tried
  again; the conflict goes to the chat as news kept for its next turn
  and to `task show`. Its later offers are made against the old base,
  and their change's queue settles them as any change's. A run whose
  answer never comes leaves the replay due, and the next turn tries it.
- **A chat closed before its next turn** moves nothing: its refs go.

## 7. Its states

As both clients will draw them (`../../draft/archive/pair.md`, 3.7;
`../../draft/one-door.md`, 8), from the records: talking, a turn
running; paused, parked; asks you, a hold on the chat or on its change
waiting for the person; landing, its change live; landed, its change
landed since the last turn; closed, its chat ended while its record
stays. The wire's names for them stay as the build before gave them. Its
work's states, and whether it is attended, are `following.md`, 6 and
7. The record goes with its refs (`README.md`, 2), keeping no snapshot: then
`task show` prints the ended task alone, as any task's.

## 8. Upgrades

- **Before deployment** there is no stored offer without a way
  (`../../draft/ways-only.md`, 9). No accept, delivery or read supplies a
  missing name from a landing slot or an old Pair record. This build
  reads none. A standing offer keeps its name whichever slot holds it;
  its successor is an offer of that name, not just the newest number.
- **The change** an offer opens is an ordinary opened change, its source
  and its link parameters, and its hold an ordinary hold naming the
  chat. The attributed failure is an optional addition to the change's
  record, absent on upgrade; an existing hold still takes Release.
- **Workers:** the finish job is a job kind an older worker doesn't
  declare, a turn that replays or merges the change's head starts in a
  form an older worker's layout can't keep, and a delivery's `way` and
  hook's identity ride on the push's ask with defaults, so none of it is
  placed there (`../../protocol/wires.md`, 5 and 8). A delivery's goals
  (2.1) ride on the push's ask with a default, none read, and a chat's
  assignment of this build carries what a worker of the build before
  can't keep, so a chat's runs wait for a worker that reads the goals file.
  New copy turns require a worker that checks the way before pushes (2).
  Already placed copy turns on older workers must drain at upgrade:
  their early pushes cannot carry that check.
- **Clients:** `AcceptOffer`, `LandOffer` renamed, its answer and
  refusals, and the copy's record with the chat's exits and offers are
  on the client's wire, its version frozen: a client of another layout
  is refused at the hello, a browser reloading and a terminal saying it
  must be upgraded (`../../protocol/wires.md`, 9).
- **The prompt without its question** (2): a meaning, not a layout:
  `StandingOffer.prompt` and `StandingOfferRow.prompt` stay text under
  the client wire's fingerprint, so no version moves, and nothing stored
  moves. An offer the build before kept keeps its prompt, its question
  with it, until it is accepted, superseded or retired, or offered again
  by code (3.1, step 2), which reads its prompt afresh; clients draw it as
  kept, under its heading. A client of the build before prints a new
  offer's prompt as it printed any.
- **A milestone's `takes`** (3.3): the stock Milestone takes both, so its
  accepts start as before; an accept resumed across the upgrade keeps
  the plan its first act saved.
- **The number at admission and the answer naming it** (2): an offer's
  write keeps its number as a member with a default, none, so a write
  the build before admitted settles taking the copy's next number, as
  that build's did. The admission's answer naming the offer is a
  variant a worker of the build before lacks: a chat's assignment of
  this build carries what such a worker can't keep, so a chat's runs
  wait for a worker that hears it, as for the goals (*Workers*), and a
  run already on one at the redeploy is drained as any message it can't
  take (jig's `protocol/channel/layouts.md`, 5.2).
- **An offer that lands first** (3.4): the offer's record, and the exit
  its admission captures, gain its landing, and an accept's progress its
  landing change, each a member with a default, none, so an offer kept
  before reads with none and lands nothing first, and an accept resumed
  across the upgrade keeps the plan its first act saved. The clients'
  wire is unchanged: `ExitTake` holds `diff`, an exit's kind is the
  ways' reader's, and the prompt is text.

## 9. Testing

Focused, with fuzzy where it says; the forge's and the engine's worlds.

- **Exits:** the stock `land`; several offered ways taking `diff`; a project
  offering none; the order of `offer`; each exit's kind, headline, line
  and `takes`.
- **Offers:** a passing delivery numbered, its record whole, with its
  way, revision, recipe, prompt and receipt; `way` left out refused naming exits, nothing pushed;
  a way that names no exit and an unread `.temper/` each refused; an unchanged saved tree offered at the saved commit; a refused
  one making none; a newer superseding; each finish relation and the
  hook's identity read from a tree; each prompt form, a budget among
  them, its spend named only while on.
- **Offered unchanged** (2): a milestone delivered with no code changed
  in a fresh chat, at the base the offer ref holds already; a delivery
  naming another exit at the newest offer's commit; one whose documents
  alone changed; each offered, numbered at admission, the write settling
  at the commit, and its answer naming the offer; the same offer again
  (way, commit and documents) admitting no write and answering nothing
  with its words; a number whose push didn't settle never used again.
  Fuzzy: deliveries of unchanged and changed trees for any exits, never
  two offers of one number, never an identical delivery admitted, and
  every delivered answer naming an offer that is kept as the write
  settles.
- **Accepting:** each refusal of 3 in order; a way no longer offered
  refused with no replacement; one still offered but changed offered
  again in that way; another landing exit refused while the chat's
  first change lives, naming it; an opening from the
  offer's commit while a later delivery moves the offer ref; the
  change's text, words, funds and link; a replay under the key; an
  accepted offer refused a second time.
- **Offers per exit:** a landing exit's and two delegate exits' offers
  standing side by side, each superseded by its own exit's newer one
  alone; an accept of a superseded one naming its way's newest; an older
  standing offer accepted after a later delivery moved the offer ref;
  each prompt form, the stock `land`'s, `change`'s, `goal`'s and
  `milestone`'s word for word, none opening with a question.
- **A milestone's goals** (2.1): the reader's form and each fault with
  its line, fuzzy over any file within the bounds read the same twice;
  at admission, none written, a fault, a goal with no budget and a
  recipe with none, a title past 60 characters, each refused with
  nothing pushed to the offer, the goal with no budget only while on,
  kept with none while off; a delegate exit whose start isn't a
  gathering ignoring them.
- **A delegate exit** (3.2): a hand-over accepted as a work beneath the
  chat, requested by it and funded from the person's pool, its words
  and its documents read-only at the offer's commit; an agent start's
  documents started at it; a `branch` start's branch made at the
  offer's commit; the person's role refusing it, nothing made; accepted
  while the chat's change is live, starting once it lands, and held once
  it fails; a replay; a started offer refused.
- **A milestone** (3.3): the milestone, its goals with their waits,
  budgets and documents, and its whole, in order; a restart between two
  acts going on at the next; a goal refused, the milestone cancelled and
  the offer standing again; `--budget` below the goals' sum refused;
  off, goals kept with none made with 0; on, an offer with one refused,
  nothing made, the chat told;
  the goals' questions waiting with the chat for its person; a way
  taking `documents` alone, the milestone's words the title alone, and
  one taking `words` alone, its goals' documents not started at the
  offer's.
- **An offer that lands first** (3.4), beside the branch tests: a goal
  way taking `diff` opening the handed change at the offer's commit and
  starting the goal once it lands; at the copy's base, starting at
  once; a live landing change opened from the offer waited on, not
  doubled; a red holding the goal and reaching the chat; a milestone's
  goals waiting on the change; a restart between two steps going on at
  the next; a refused work leaving the change and the offer standing;
  the change's budget the landing exit's start budget or none, and
  `--budget` the work's alone; an offer whose landing exit changed
  offered again; the prompt's first landing, with and without a commit
  to land.
- **Headed by its way** (2): `task show` heading each offer with its
  exit's headline and its title, and by its title alone where no exit
  names its way.
- **The finish job:** `same` and `none` running none; `other` passing,
  refused with its tail, refused for a tracked file changed; the job not
  placed on a worker that doesn't declare it.
- **Repairs:** a red CI and a review holding a linked change for a live
  chat, asking once; the yes by words and by release; a repair's turn
  starting from the change's head; its offer updating the change, gated
  again; a refusal and a stale push held again; the chat closed
  releasing to temper's repair. A failed landing gate wakes its chat
  once across repeated hands and restart without holding the change;
  the brief names both failed tests and the candidate's job pins; the
  accepted repair pushes under the branch lease and passes fresh gates.
- **After landing:** offers retired; the next turn replaying onto the
  tip, a squash's and a repair's work not coming back; a conflict
  keeping the old copy, told.
- **Upgrades:** a named offer survives restart, including the explicit
  rename in 3.1; no offer is accepted by interpreting a missing name.
- **Fuzzy:** deliveries, saves, accepts, repairs, revisions of the
  project's ways and closes in any order: one change in flight, never a
  landed offer's commit not the offer's, never an accept at a recipe the
  offer doesn't keep, the copy written only by its chat and the move.

## 10. Later

- **A goal added to a chat's milestone** after its accept, which its
  whole forbids: another offer starts other work.
- **Duplicate checks** between `deliver` and `finish` beyond the link
  rule, the user's "tbd" (`../../draft/archive/pair.md`, opening).
- **A replay after a conflict** tried again, or offered to the agent as
  a merge.
- **A landing exit's offer with nothing to land:** a copy offered at its
  base for a landing exit opens a change with no commit of its own;
  refusing it at admission is a later choice.
