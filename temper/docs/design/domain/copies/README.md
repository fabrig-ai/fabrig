# The chat and its copy

## Purpose

A chat holding a copy: an agent in conversation with its person, with
a copy of the project's repository of its own, a branch on the forge
and a warm checkout on a worker. It edits and runs there as an
implementer does, and offers what it delivers through the project's
exits for its person to accept by code. It is the one door through
which a person works on code and starts changes, work and milestones.

## Ideas

- **The chat:** a Finite run in conversation, the root of its own work,
  with no closer. A reply, `wait` or `finish` parks it; its person's
  words wake it; only its person's cancel ends it. Its requester is its
  one participant.
- **Two refs, the copy and the offer** (`<prefix><root>/p<task>`,
  `/o<task>`): made at the landing branch's tip as its hold is taken,
  that commit the copy's **base**; saves and deliveries move the copy,
  a passing delivery alone the offer; both deleted as it closes.
- **Saved each turn,** unchecked, by the host under the copy's lease; a
  save refused, stale or failed keeps the last one, and the chat hears.
- **Warm between turns:** the workspace is reused, reset to the copy's
  head with its ignored files kept.
- **It holds an implementer's tools and starts nothing:** jig refuses
  its creations; its sub-agents inspect alone; its brief lists its
  exits and, for a gathering exit, the goals file's form.
- **Exits and offers:** its exits are the ways the project's newest
  revision offers that have `takes`. A passing delivery is an offer for
  one exit: numbered, kept with its way, recipe, documents' commit and
  a prompt code computes. One offer stands per exit; one the same as
  the standing one makes none.
- **Accepting is its person's act,** by code: a landing exit opens a
  change of the person's own from the offer's commit; a delegate exit
  starts its way's work beneath the chat, the person funding it; one
  taking `diff` first lands the commit through the landing exit; a
  milestone exit makes the milestone and its goals from the goals file
  ([goals-file.md](goals-file.md)).
- **Repairs:** while the chat is open, a red CI or a review asking for
  changes holds its change and asks the person once; their yes wakes
  the chat, whose repair offer updates the change.
- **After its change lands** the copy's later commits are replayed onto
  the merge commit at its next turn, and its standing offers retire.
- **Wake:** a delivery's `wake` has its change's end wake the chat once.
- **Following its work:** a landing or red of the work it started is
  news; that work's questions are the chat's, answered by `decided` or
  asked of its person by a card of its own. A client with the chat open
  attends it, by a lease held in memory.
- **Holdings:** a repair, unsaved documents, a work line, a sent file;
  an unheard repair or unsaved documents is signalled again, then
  raised after six hours.
- **Read:** its files and diff from its base or its turn's start, by a
  bounded comparison of two trees; its `.temper/` judged as it would
  land, drawn as the view `way NAME tN`.
- **Files:** `received` and `to-hand`, workspace directories never
  saved; the engine carries their bytes in pieces and keeps the newest
  handed files until the chat closes.
- **Bounds:** its own budget pays its turns; an idle chat asks once per
  idle span whether to keep it; live copies per person are capped.
- **Closing:** the person's cancel or `chat close` moves each live task
  beneath it to the person, then cancels it: refs deleted, cards
  cancelled, its questions the person's. A change it opened stays.

## Invariants

- The copy is written only by its chat's runs and the offer only by a
  checked delivery, each under the lease the copy's record keeps; any
  other push is refused at admission; another identity's is drift.
- No turn is assigned until both refs are confirmed; a copy never falls
  back to a read-only checkout.
- A copy's or offer's ref is refused as a source anywhere a branch is.
- An accept takes the newest standing offer for its way, offered at the
  way the project offers now; it is keyed and never runs twice.
- One change of the chat's own is in flight at a time.
- A turn that changed nothing saves nothing.
- From its close's start a chat accepts, follows and wakes for nothing.

## Edges

- **jig:** the chat's task, run, holds, idle bound, cards and compound
  close. **smith:** the run, `deliver` with `way` and `wake`, `save`.
- **The forge** ([../forge/README.md](../forge/README.md)) keeps the
  copy's record, admits its pushes, opens and lands its changes.
- **Ways** ([../ways/README.md](../ways/README.md)) give its exits and
  start a delegate's work.
- **The worker** ([../worker/README.md](../worker/README.md)) prepares,
  saves, carries files and reads the goals file at each delivery.
- **Documents** ([../documents/README.md](../documents/README.md)) are
  saved with the copy; an offer keeps their commit.
- **The clients** read its record, changes, offers, files and work
  through `temper ctl` and the pages, by the copy's watch.

## Decisions

- Offers accepted by code, never an agent turn: the person owns and
  funds what lands or starts. Ways are exits, not entrances.
- An accept isn't fenced against the chat's turn: it takes the pinned
  commit in one step. A refused accept offers the same commit again.
- No ref per offer: the offer ref and the forward-moving copy pin every
  standing commit until a replay retires them.
- A prompt says only what the work waits for and may spend; a client
  heads it with its way's headline and title.
- The project's landing exit is the first landing exit `offer` names.
- A milestone's accept is three keyed acts in order, resumed after a
  restart: no new act shape of jig's.
- Saved unchecked each turn, readable as change branches: work survives
  a lost worker; starting a chat agrees to it.
- A copy follows only its own change's landing, not main: a replay
  rewrites commits and forces a push.
- The idle bound is a jig hold the forge sets: no sweep.
- The person's close is a compound request built from a read of the
  live delegates; the deployment's own close moves those the person
  funds and cancels those the chat funds.
- Attending is a 90-second lease in memory: a gone client lapses.
- A sent file reaches the workspace in pieces on the worker's link,
  never in the capped assignment; the worker's tell is the sure word.
- Files stay out of git; a chat keeps one by adding it to its copy.
- A restarted accept resumes by itself only while the accepting
  sign-in lives; otherwise on the person's same-key retry.

## In the code

- `temper-engine-domain-forge`: `domain::copy_branch` (refs, base,
  saves, replay), `copy_repair`, `copy_holdings`, `copy_attention`,
  `sent_files`, `handed_files`, `copy_tree`.
- `temper-engine-domain-forge-vocabulary`, `copies`: `CopyRecord`,
  `CopyView`, `StandingOffer`, `CopyHolding`.
- `temper-engine-domain-ways`, `work::accept`.
- `temper-engine-domain-views`, `copy_changes`;
  `temper-engine-domain-translate`, `copy_news` and `offered_goals`;
  `temper-engine-domain`'s route `copy_hearing`.
- `temper-protocol-ways`, `goals`: the goals file's one reader.
- `temper-worker-domain-checkout`, `files`; the pages'
  `pages::chat::copy` and `files` in `temper-client-domain-pages`.

## Contracts

- [goals-file.md](goals-file.md): the goals file for a milestone exit.

## Open questions

- Unbuilt work and the questions awaiting the user:
  [unbuilt.md](unbuilt.md).
