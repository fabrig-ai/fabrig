# A chat's exits, its offers, and accepting one

Provisional, 2026-11-29, from `../../draft/archive/pair.md`, sections 3.4 to
3.7 (`../../draft/archive/pair.execution.md`, P1), and `../../draft/one-door.md`,
4.1 to 4.3 and 5's first item (`../../draft/one-door.execution.md`, C1).
What a chat (`README.md`) offers when it delivers, and for which of its
exits; how its person accepts an offer, by code, with no agent turn; how
the change a landing exit opens is repaired while the chat is open; and
how the copy moves onto the base once that change lands. The change
itself is temper's change procedure (`../forge/change/README.md`),
opened as `OpenChange` opens one (`../forge/change/opened.md`). In this
build every exit is a landing exit (`../../protocol/way-file.md`, 4.4);
delegate exits come with C3.

## 1. In one page

- **Its exits** (2): the ways the project's newest revision offers that
  have `takes`, in `offer`'s order; the stock's is `land`.
- **A passing delivery is an offer for one exit** (2): `deliver { title,
  body, way }`, `way` left out the landing exit; checked by the
  `deliver` hook in the agent's turn, pinned in the offer ref, its
  receipt bound to it, and kept by the host with a number, its way, the
  recipe it was read at, a prompt computed by code, and its words.
- **Accepting is its person's act** (3): `temper ctl task accept TASK
  OFFER --budget B --key K`. Code checks the offer is the newest for
  its way, stands, and was offered at the way the project offers now,
  runs the `finish` hook only where it is another hook (4), and opens a
  change of the person's own from exactly that commit into the base,
  funded apart; the queue lands it.
- **One change in flight** (3): a new offer is accepted once that change
  has ended, or as its repair.
- **Its repairs are the copy's** while the chat is open (5): a red CI or
  a review asking for changes holds the change for the chat, asks the
  person once, and their yes wakes the agent; its repair's offer,
  accepted, updates the change at the head the repair started from.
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
  `way` an optional field (smith's `protocol/charter.md`, 2.1): the
  `deliver` hook checks the checkout, a refusal going back to the agent
  with its output's tail (smith's `domain/run-delivery.md`, 1.1), so it
  fixes and delivers again before its person hears of anything.
- **Passing,** the host commits the tree and pushes it to the copy, then
  pushes the same commit to the offer, each under its lease (`README.md`,
  2). A tree unchanged since the copy's last save is a delivery too: the
  saved commit is checked and offered, with no new commit
  (`../worker/checkouts-push.md`, 3, for a copy's hold). A tree
  unchanged since the copy's last delivery answers nothing, as smith
  says (smith's `domain/run-delivery.md`, 1.2).
- **What the worker reads in the checked tree,** reported with the
  delivery: the finish hook's relation, `same` where
  `.temper/hooks/finish` is a link to `deliver` by the hooks' link rule,
  or where the checkout has no `.temper/hooks/` and one check stands for
  both moments; `none` where `.temper/hooks/` holds no `finish`; `other`
  otherwise, a file of its own, though its bytes be `deliver`'s
  ([../../draft/hooks.md](../../draft/hooks.md), 3.1); and the `deliver`
  hook's identity, the object id of `.temper/hooks/deliver` in the
  offered commit's tree, or none where the tree holds none.
- **How the host hears it:** the offer's push is admitted as any push
  is (`../forge/writes.md`, 2), its ask carrying the delivery's title,
  body and way, as the agent gave it or none, the finish relation and
  the hook's identity, which only the worker's checked path sends; the
  engine admits a push to the offer with them alone, and from the
  chat's attempt alone.
- **Its exit, at admission:** before it admits the push, the engine
  reads the exit at the project's newest good revision: the way the
  delivery names, or the landing exit where it names none. A delivery
  naming no exit is refused, nothing pushed to the offer, the refusal
  reaching the agent as the delivery's does: ``way `ship` isn't one of
  this chat's exits; its exits: land``; so is one naming none where the
  project offers no landing exit, ``this project's ways offer no
  landing exit, so nothing delivered can be offered``, and one made
  while the project's `.temper/` is unread. A chat whose record is the
  stock Pair's of the build before offers for its record's `offers`
  recipe, whatever it names (8).
- **Pinned, then kept:** the offer ref holds the offer's commit before
  the offer is kept, and the offer is kept as that push's write settles
  at the commit, dropped where it doesn't, so nothing is offered whose
  commit isn't pinned and checked.
  The documents commit waits in a row keyed by the offer ref and write order
  until the push settles.
- **The host keeps it** on the copy's record, numbered from 1 per copy:
  its commit; the copy's base it was checked against; its documents'
  commit, the chat's documents as that delivery saved them, none where it
  has none (`../documents/README.md`, 6); its **receipt**,
  the finish hook's relation, the `deliver` hook's identity and its
  outcome, passed, since only a passing check makes an offer, binding
  the commit, the base and the documents' commit; its
  **way**, and the repository revision its exit was read at; its
  **recipe**, the exit's start recipe as the resolution writes it, the
  change text (`../../protocol/way-file.md`, 7.1), and that recipe's
  `budget` where it sets one; its **prompt** (below); the change it
  repairs and the head that repair started from, where it was made in a
  repair's turn (5); its words, the title and the description, as the
  delivery gave them; and its state: standing, superseded by a newer
  number, landed, or retired (6).
- **One standing offer per way:** a newer delivery for the same exit
  supersedes it; edits after an offer are saved to the copy
  (`README.md`, 3), and the offer stands for its commit. A chat has one
  exit in this build, so its record keeps one offer, as the build before
  kept.
- **Its prompt,** computed by code as the offer is kept, never written
  by the agent, and drawn as kept: the question its exit's kind asks,
  `Land this?` for a landing exit; then ` It lands ` and what the
  recipe's resolved criteria wait for, joined by `, ` in this order:
  `after CI` where `ci`, `once up to date` where `up_to_date`, `after its
  review` or `after its N reviews` for the blocking gates of the change
  text that no rule alone adds, and `after N approvals` for each
  approval, `after 1 approval` for one; `at once` where none; then `.`;
  then, where the recipe sets a budget, ` It may spend up to AMOUNT.`,
  AMOUNT printed as `temper ctl` prints a budget. The stock `land`'s:
  `Land this? It lands after CI, once up to date.` The floor's rules,
  which may add waits by the paths a change touches, are the change's
  to compute when it starts, not the prompt's.
- **What its person reads** (`README.md`, 6): its number, its way, its
  commit, its title cut at 60 characters, how many saves came after it,
  and its prompt.

## 3. Accepting an offer

`temper ctl task accept TASK OFFER --budget B --key K`, Land this's
`task land` renamed, sent as the client wire's keyed `AcceptOffer` (8).
The engine decides it in one step, with no agent turn:

1. **Refusals, in order, nothing made:** a task that isn't a chat, or
   has ended; a sender who isn't its requester; an offer it has never
   made; one superseded, naming the newest; one retired, saying its base
   moved; one landed; while another change of the chat's is live, any
   offer but a repair of that change (5), naming the change. Then, for
   an offer that names its way, at the project's newest good revision:
   its way **no longer offered** as an exit of its kind, naming the way
   and the exits offered, ``way `land` is no longer an exit in acme; its
   exits: ship``; or its **recipe changed**, the exit's start recipe
   there not the one the offer keeps, naming the way and both revisions,
   ``way `land` changed at revision 14 since offer 3 was made at revision
   12``. A replay under the same key answers the first answer, as every
   keyed request's (jig's `domain/people/acts.md`, 1).
2. **Offered again, by code:** either of the last two refusals, where
   the newest revision offers a landing exit, makes in the same step a
   new offer of the same commit for that exit, its recipe and prompt
   read afresh, its receipt the refused offer's, and the refusal names
   it: ``…; offer 4 stands for the same commit``. The chat hears both as
   news kept for its next turn (5, *Told*). Nothing is pushed: the offer
   ref already holds the commit.
3. **A repair of the live change** updates that change (5), and the
   answer names it.
4. **Otherwise it opens the change** as `OpenChange` does
   (`../forge/change/opened.md`, 3), by the same builder: the person's
   own, its requester, root and funder, funded by `--budget`, reserved
   from the person's pool; into the repository's landing branch; with
   the change text the offer keeps, so its landing and gates are the
   exit's through the work's own rule (`../ways/README.md`, 7); for an
   offer naming no way (8), the change text of the recipe the record's
   `offers` names (`../ways/README.md`, 6), as before. Its title is the
   offer's title and its body the offer's description. Its source
   (parameter 19) is the offer ref at the offer's commit, and its link
   to the chat is parameter 20 (`../forge/change/opened.md`, 3.1). Its
   words: `Landed by person N from offer K of task T at COMMIT into
   INTO.`, then a blank line and the description. jig's refusals of the
   creation come back whole, as `OpenChange`'s do.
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

## 4. The finish job

A worker job of temper's, kind 5, placed only on a worker that declares
it (`../worker/jobs.md`):

- **Its checkout:** the copy's repository at the offer's commit exactly,
  with `refs/temper/landing` pinned at the offer's base, as a
  delivery's check has it (smith's `domain/run-delivery.md`, 1.1).
- **What it runs:** where asked, `.temper/hooks/finish` of that tree,
  given and bounded as a `finish` hook is ([../../draft/hooks.md](../../draft/hooks.md), 3.1 and 3.4):
  no credential, its timeout from the tree's `.temper/hooks/config.toml`
  within the project's ceiling. Exit 0 passes; any other refuses, with
  its output's tail. A run that leaves a tracked file changed is refused,
  naming it.
- **What it pushes:** for an update (5), on a pass, the offer's commit to
  the change's branch under its lease at the head the repair started
  from; for an opening, nothing, since the change makes its own branch
  (3).
- **Its answer:** passed, with the push's receipt where it pushed;
  refused, with the tail; stale, the change's branch not at the expected
  head; or failed, tried again within its tries, as a job is. A job that
  fails past its tries holds the change, its words saying why.

## 5. The open change's repairs

- **The copy's while the chat is open:** where the change's procedure would
  start a repair for a red CI blamed on it or a counted review asking
  for changes (`../forge/change/repairs.md`, 1), a change linked to a
  live chat is held instead, its cause the copy, its words what
  failed and the head it failed at: `2 checks failed at 1a2b3c4: task T
  repairs it`. Its other holds keep their own release, and its
  resolutions stay temper's.
- **The ask:** that hold reaches the person as a hold of a task they
  made does, one entry per hold (jig's `domain/tasks/proposals.md`, 3):
  code asks once, while no turn runs.
- **Told:** the chat hears of its copy through a subscription temper
  makes for it as its copy is made, a topic of the forge's naming the
  chat (`../forge/topics.md`): its change held for it, with what
  failed and the head; the finish job refusing its change; its change
  landed or ended; a replay's conflict; a save refused, failed or stale
  (`README.md`, 3); an accept refused for its way, and the offer made
  again (3). Each is news kept for its next turn, never waking it, but
  the yes below.
- **The yes:** the person's words to the chat wake it, with the news
  in its inbox; or the person releases the change's hold, and the
  change waits for the chat's repair, held no more, while temper sends
  the chat news that wakes it: `Person N asks you to repair change C
  at HEAD: WHAT`.
- **A repair's turn:** every turn of the chat that starts while its
  change waits for its repair, held for it or released to it, starts
  with the change's head merged into the copy, so that what the queue
  did to it is there; a conflict leaves the merge in progress for the
  agent, as a merge start does (smith's `domain/run-delivery.md`, 1.3).
  Its deliveries are offers for that change, made from that head, for
  the exit that opened it.
- **Accepted** (3, step 3), a repair's offer updates the change once its
  writers have settled and it has left the queue: the finish job runs
  (4), asked to run the hook where the offer's relation is `other`, and
  pushes the offer's commit to the change's branch under its lease at
  the head the repair started from. The change takes the pushed head as
  a repair's: its stale evidence is dropped, its hold released, and it
  is gated again. A refusal holds it for the copy again, its words the
  hook's tail; a stale push holds it so, its words saying the change
  moved, and the next repair's turn starts from the new head.
- **Closing the chat** releases a change it holds or waits for to
  temper's automatic repairs, deciding afresh; the change stays open,
  its person's. **Closing the change** ends its repairs, and the chat may
  offer again.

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
stays. The wire's names for them stay as the build before gave them. The
record goes with its refs (`README.md`, 2), keeping no snapshot: then
`task show` prints the ended task alone, as any task's.

## 8. Upgrades

- **Stored:** the offers live in the copy's record (`README.md`, 7). An
  offer gains its way, its revision, its recipe, its prompt and its
  hook's identity, each with a default: an offer of the build before
  reads as naming no way and keeping no recipe, its prompt computed as
  it is read, from the record's `offers` recipe, as that build's was, and
  its receipt's hook unknown. Such an offer is accepted as that build
  landed one (3, step 4), with neither of step 1's way refusals.
- **The old Pair's record:** a work whose record holds the stock Pair's
  recipes, its holder's naming its change recipe in `offers`
  (`../ways/README.md`, 6), keeps offering for that recipe and landing
  by it; nothing new writes such a record (`../../protocol/way-file.md`,
  11).
- **The change** an offer opens is an ordinary opened change, its source
  and its link parameters, and its hold an ordinary hold naming the
  chat, so a build that doesn't know chats reads both as today's.
- **Workers:** the finish job is a job kind an older worker doesn't
  declare, a turn that replays or merges the change's head starts in a
  form an older worker's layout can't keep, and a delivery's `way` and
  hook's identity ride on the push's ask with defaults, so none of it is
  placed there (`../../protocol/wires.md`, 5 and 8).
- **Clients:** `AcceptOffer`, `LandOffer` renamed, its answer and
  refusals, and the copy's record with the chat's exits and offers are
  on the client's wire, its version frozen: a client of another layout
  is refused at the hello, a browser reloading and a terminal saying it
  must be upgraded (`../../protocol/wires.md`, 9).

## 9. Testing

Focused, with fuzzy where it says; the forge's and the engine's worlds.

- **Exits:** the stock `land`; a project's landing exit; a project
  offering none; the order of `offer`; each exit's kind, headline, line
  and `takes`.
- **Offers:** a passing delivery numbered, its record whole, with its
  way, revision, recipe, prompt and receipt; `way` left out offered for
  the landing exit; a way that names no exit, a project with no landing
  exit and an unread `.temper/` each refused, nothing pushed to the
  offer; an unchanged saved tree offered at the saved commit; a refused
  one making none; a newer superseding; each finish relation and the
  hook's identity read from a tree; each prompt form, a budget among
  them.
- **Accepting:** each refusal of 3 in order; a way no longer offered
  and a changed recipe each refused and offered again, and the way gone
  with no landing exit left offered again by none; an opening from the
  offer's commit while a later delivery moves the offer ref; the
  change's text, words, funds and link; a replay under the key; an
  accepted offer refused a second time.
- **The finish job:** `same` and `none` running none; `other` passing,
  refused with its tail, refused for a tracked file changed; the job not
  placed on a worker that doesn't declare it.
- **Repairs:** a red CI and a review holding a linked change for a live
  chat, asking once; the yes by words and by release; a repair's turn
  starting from the change's head; its offer updating the change, gated
  again; a refusal and a stale push held again; the chat closed
  releasing to temper's repair.
- **After landing:** offers retired; the next turn replaying onto the
  tip, a squash's and a repair's work not coming back; a conflict
  keeping the old copy, told.
- **Upgrades:** a copy record and a Pair work's record of the build
  before read, offered and accepted as before.
- **Fuzzy:** deliveries, saves, accepts, repairs, revisions of the
  project's ways and closes in any order: one change in flight, never a
  landed offer's commit not the offer's, never an accept at a recipe the
  offer doesn't keep, the copy written only by its chat and the move.

## 10. Later

- **Delegate exits** (`../../draft/one-door.execution.md`, C3), each
  way's offer then pinned in a ref of its own, and a way taking an
  offer's documents.
- **Duplicate checks** between `deliver` and `finish` beyond the link
  rule, the user's "tbd" (`../../draft/archive/pair.md`, opening).
- **A replay after a conflict** tried again, or offered to the agent as
  a merge.
