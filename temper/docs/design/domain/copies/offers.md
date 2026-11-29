# A copy's offers, and "Land this"

Provisional, 2026-11-29, from `../../draft/archive/pair.md`, sections 3.4 to 3.7
 (`../../draft/archive/pair.execution.md`, P1). What a copy's holder
(`README.md`) offers when it delivers; how its person lands an offer,
by code, with no agent turn; how the change it opens is repaired while
the copy is open; and how the copy moves onto the base once that change
lands. The change itself is temper's change procedure
(`../forge/change/README.md`), opened as `OpenChange` opens one
(`../forge/change/opened.md`).

## 1. In one page

- **A passing delivery is an offer** (2): checked by the `deliver` hook
  in the agent's turn, pushed to the copy, the offer ref moved to it,
  and kept by the host with a number, its commit, its base, its check
  and its words.
- **"Land this" is its person's act** (3): `temper ctl task land TASK
  OFFER --budget B --key K`. Code checks the offer is the newest and
  stands, runs the `finish` hook only where it is another hook (4), and
  opens a change of the person's own from exactly that commit into the
  base, funded apart; the queue lands it.
- **One change in flight** (3): a new offer is landed once that change
  has ended, or as its repair.
- **Its repairs are the copy's** while the copy is open (5): a red CI or
  a review asking for changes holds the change for the copy, asks the
  person once, and their yes wakes the agent; its repair's offer,
  landed, updates the change at the head the repair started from.
- **After it lands** (6), the copy's work since the landed offer is
  replayed onto the new base at the holder's next turn, and the offers
  made before are retired.

## 2. An offer

- **`deliver { title, body }`,** smith's, in the agent's turn: the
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
- **The finish hook's relation,** read by the worker in the checked tree
  and reported with the delivery: `same` where `.temper/hooks/finish` is
  a link to `deliver` by the hooks' link rule, or where the checkout has
  no `.temper/hooks/` and one check stands for both moments; `none`
  where `.temper/hooks/` holds no `finish`; `other` otherwise, a file of
  its own, though its bytes be `deliver`'s ([../../draft/hooks.md](../../draft/hooks.md), 3.1).
- **How the host hears it:** the offer's push is admitted as any push
  is (`../forge/writes.md`, 2), its ask carrying the delivery's title and
  body and the finish relation, which only the worker's checked path
  sends; the engine admits a push to the offer with them alone, and from
  the holder's attempt alone. The offer is kept as that push's write
  settles at the commit, and dropped where it doesn't.
- **The host keeps it** on the copy's record, numbered from 1 per copy:
  its commit; the copy's base it was checked against; the finish hook's
  relation; the change it repairs and the head that repair started
  from, where it was made in a repair's turn (5); its words, the title
  and the description, as the delivery gave them; and its state:
  standing, superseded by a newer number, landed, or retired (6).
- **A newer delivery supersedes it;** edits after an offer are saved to
  the copy (`README.md`, 3), and the offer stands for its commit.
- **What its person reads** (`README.md`, 6): its number, its commit,
  its title cut at 60 characters, how many saves came after it, and the
  line saying what its landing waits for, computed from its change
  recipe's resolved landing (`../ways/README.md`, 7), never the agent's
  words: `lands after CI` where `ci`, `once up to date` where
  `up_to_date`, `after N approvals` for each approval, joined in that
  order; `lands at once` where none.

## 3. "Land this"

`temper ctl task land TASK OFFER --budget B --key K`, sent as the
client wire's keyed `LandOffer` (8). The engine decides it in one step,
with no agent turn:

1. **Refusals, in order, nothing made:** a task that isn't a copy's
   holder, or has ended; a sender who isn't its requester; an offer it
   has never made; one superseded, naming the newest; one retired,
   saying its base moved; one landed; and, while another change of the
   copy's is live, any offer but a repair of that change (5), naming the
   change. A replay under the same key answers the first answer, as
   every keyed request's (jig's `domain/people/acts.md`, 1).
2. **A repair of the live change** updates that change (5), and the
   answer names it.
3. **Otherwise it opens the change** as `OpenChange` does
   (`../forge/change/opened.md`, 3), by the same builder: the person's
   own, its requester, root and funder, funded by `--budget`, reserved
   from the person's pool; into the repository's landing branch; with
   the change text of the recipe the holder's `offers` names
   (`../ways/README.md`, 6), so its landing and gates are the way's
   through the work's own rule (`../ways/README.md`, 7); its title the
   offer's title and its body the offer's description. Its source
   (parameter 19) is the offer ref at the offer's commit, and its link
   to the copy's holder is parameter 20 (`../forge/change/opened.md`,
   3.1). Its words: `Landed by person N from offer K of task T at COMMIT
   into INTO.`, then a blank line and the description. jig's refusals of
   the creation come back whole, as `OpenChange`'s do.
4. **Taking, for a handed change,** keeps the offer's commit at once,
   reading no ref, so a delivery that moves the offer meanwhile changes
   nothing of it; where the offer's finish relation is `other` it runs
   the finish job first (4), and makes its own branch at that commit once
   the job passes. A refusal ends the change failed, its words the
   hook's tail, and the holder hears it (5, *Told*).
5. **The queue lands it,** as any change, under the floor and the work's
   own rule; its proof and gates hold for whatever candidate the queue
   makes of it.

- **Linked:** the copy's record names the change and the offer it
  landed; the offer is landed. The answer names the change.
- **No fence.** Nothing here waits for the holder's turn or stops one:
  the change takes a commit, not a ref, the finish job checks that
  commit, and the copy's own refs are written by its holder alone
  (`README.md`, 2), so a turn running meanwhile changes nothing of what
  lands (`../../draft/archive/pair.status.md`, *Design departs*).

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

- **The copy's while it is open:** where the change's procedure would
  start a repair for a red CI blamed on it or a counted review asking
  for changes (`../forge/change/repairs.md`, 1), a change linked to a
  live copy's holder is held instead, its cause the copy, its words what
  failed and the head it failed at: `2 checks failed at 1a2b3c4: task T
  repairs it`. Its other holds keep their own release, and its
  resolutions stay temper's.
- **The ask:** that hold reaches the person as a hold of a task they
  made does, one entry per hold (jig's `domain/tasks/proposals.md`, 3):
  code asks once, while no turn runs.
- **Told:** the holder hears of its copy through a subscription temper
  makes for it as its copy is made, a topic of the forge's naming the
  holder (`../forge/topics.md`): its change held for it, with what
  failed and the head; the finish job refusing its change; its change
  landed or ended; a replay's conflict; a save refused, failed or stale
  (`README.md`, 3). Each is news kept for its next turn, never waking
  it, but the yes below.
- **The yes:** the person's words to the holder wake it, with the news
  in its inbox; or the person releases the change's hold, and the
  change waits for the holder's repair, held no more, while temper sends
  the holder news that wakes it: `Person N asks you to repair change C
  at HEAD: WHAT`.
- **A repair's turn:** every turn of the holder that starts while its
  change waits for its repair, held for it or released to it, starts
  with the change's head merged into the copy, so that what the queue
  did to it is there; a conflict leaves the merge in progress for the
  agent, as a merge start does (smith's `domain/run-delivery.md`, 1.3).
  Its deliveries are offers for that change, made from that head.
- **Accepted** (3, step 2), a repair's offer updates the change once its
  writers have settled and it has left the queue: the finish job runs
  (4), asked to run the hook where the offer's relation is `other`, and
  pushes the offer's commit to the change's branch under its lease at
  the head the repair started from. The change takes the pushed head as
  a repair's: its stale evidence is dropped, its hold released, and it
  is gated again. A refusal holds it for the copy again, its words the
  hook's tail; a stale push holds it so, its words saying the change
  moved, and the next repair's turn starts from the new head.
- **Closing the copy** releases a change it holds or waits for to
  temper's automatic repairs, deciding afresh; the change stays open,
  its person's. **Closing the change** ends its repairs, and the copy may
  offer again.

## 6. After it lands

- **The offers retire:** as the change lands, every standing offer of
  the copy, all made against the old base, is retired; the next needs a
  fresh delivery.
- **The copy moves at the next turn:** the holder's next turn starts
  with a replay: the copy's commits after the last offer the change
  landed, merge commits dropped, replayed in order onto the landing
  branch's head the record took as the change landed, an exact commit,
  not merged, so that what a repair dropped or a squash rewrote doesn't
  come back. With none after it, the copy is that commit. As it
  prepares, the worker pushes the replayed copy under its lease at the
  copy's head, the one push temper forces, admitted as a replay's alone,
  on a ref its holder alone writes and no one builds on
  (`../../README.md`, 5), and the copy's record takes that commit as its
  base once the write settles.
- **A conflict** keeps the old copy and its base: the turn starts from
  it, the run's answer names the files, and the replay is not tried
  again; the conflict goes to the holder as news kept for its next turn
  and to `task show`. Its later offers are made against the old base,
  and their change's queue settles them as any change's. A run whose
  answer never comes leaves the replay due, and the next turn tries it.
- **A copy closed before its next turn** moves nothing: its refs go.

## 7. Its states

As both clients will draw them (`../../draft/archive/pair.md`, 3.7), from the
records: pairing, a turn running; paused, parked; asks you, a hold on
the holder or on its change waiting for the person; landing, its change
live; landed, its change landed since the last turn; closed, its holder
ended while its record stays. The record goes with its refs
(`README.md`, 2), keeping no snapshot: then `task show` prints the
ended task alone, as any task's.

## 8. Upgrades

- **Stored:** the offers live in the copy's record (`README.md`, 7); the
  change an offer opens is an ordinary opened change, its source and
  its link parameters, and its hold an ordinary hold naming the copy's
  holder, so a build that doesn't know copies reads both as today's.
- **Workers:** the finish job is a job kind an older worker doesn't
  declare, and a holder's turn that replays or merges the change's head
  starts in a form an older worker's layout can't keep, so neither is
  placed there (`../../protocol/wires.md`, 5 and 8).
- **Clients:** `LandOffer`, its answer and the copy's record are new on
  the client's wire, its version frozen: a client of another layout is
  refused at the hello, a browser reloading and a terminal saying it
  must be upgraded (`../../protocol/wires.md`, 9).

## 9. Testing

Focused, with fuzzy where it says; the forge's and the engine's worlds.

- **Offers:** a passing delivery numbered, its record whole; an
  unchanged saved tree offered at the saved commit; a refused one
  making none; a newer superseding; each finish relation read from a
  tree.
- **"Land this":** each refusal of 3 in order; an opening from the
  offer's commit while a later delivery moves the offer ref; the
  change's text, words, funds and link; a replay under the key.
- **The finish job:** `same` and `none` running none; `other` passing,
  refused with its tail, refused for a tracked file changed; the job not
  placed on a worker that doesn't declare it.
- **Repairs:** a red CI and a review holding a linked change for a live
  copy, asking once; the yes by words and by release; a repair's turn
  starting from the change's head; its offer updating the change, gated
  again; a refusal and a stale push held again; the copy closed
  releasing to temper's repair.
- **After landing:** offers retired; the next turn replaying onto the
  tip, a squash's and a repair's work not coming back; a conflict
  keeping the old copy, told.
- **Fuzzy:** deliveries, saves, landings, repairs and closes in any
  order: one change in flight, never a landed offer's commit not the
  offer's, the copy written only by its holder and the move.

## 10. Later

- **Duplicate checks** between `deliver` and `finish` beyond the link
  rule, the user's "tbd" (`../../draft/archive/pair.md`, opening).
- **A replay after a conflict** tried again, or offered to the agent as
  a merge.
