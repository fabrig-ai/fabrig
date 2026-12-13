# A chat woken by its offer's end

Provisional, 2026-12-13, from Free Ekanayaka's request of that day: a
chat that offers its work to land, with a next step waiting on the
landing ("offer the milestone once offer 1 has landed"), slept through
the landing until its person wrote to it. A chat now asks, as it
delivers, to be woken once the change its offer opens lands, or ends
without landing. This document is that choice, what keeps it, the end
that wakes the chat, the wait its person reads meanwhile, and what the
agent is told. The offer and its accept are `offers.md`'s; the lines the
chat hears are `following.md`, 3's; the record of what a task waits on is
jig's `domain/engine/waits.md`.

## 1. In one page

- **The choice** (2): `deliver`'s optional `wake`, `yes` or `no`, off
  when left out, the offering agent's alone, per offer: no setting of
  the chat or the project, and no landing wakes a chat that didn't ask.
- **Kept on the offer,** its own: a newer offer for the same exit
  carries its own choice, never the old one's, and an offer whose prompt
  says it (2).
- **Carried by the change** an accept opens from the offer into the
  base, from the offer whose commit it lands (3).
- **Woken once** by that change's end: its line, landed or not, is news
  that wakes the chat, never a closed one (4).
- **The wait shows** meanwhile, on jig's record of what the chat waits
  on, so `task show`, the terminal and the browser say it (5).
- **The agent is told** when to ask, by the field's line and its
  charter (6).
- The person's own accept is unchanged: the choice only says whether
  the chat wakes once the change ends.

## 2. The choice

- **`wake`,** an optional field of a chat's delivery beside `way`
  (`offers.md`, 2): `yes` asks to be woken once the change an accept of
  the offer opens into the base ends, landed or not (3); `no`, or left
  out, asks nothing, and the chat hears that end as kept news, as every
  other line of its work. Any other value is refused before the copy,
  documents or offer are published, as a delivery naming no way is:
  ``deliver: `wake` is `yes` or `no`; leave it out for no``. It is text,
  as every field of smith's contract is (smith's
  `protocol/charter.md`, 2.1), at most 3 bytes, with a line for the
  agent (6).
- **Every exit takes it,** and it acts on the change an accept opens
  from the offer into the base: a landing exit's (`offers.md`, 3.1) and
  a delegate exit's landing first (`offers.md`, 3.4). A delegate exit
  that lands nothing first opens none, so its `yes` wakes nothing more:
  its work is a delegate of the chat, whose result and questions reach
  it already (`following.md`, 3). Such a delivery isn't refused: whether
  an offer lands first is its commit's, read at admission, not the
  agent's to know. *Turned down:* refusing `wake` on a delegate exit,
  which would refuse an offer that does land first.
- **Kept on the offer,** a member of its record (`offers.md`, 2, *The
  host keeps it*), riding the push's ask beside its way (`offers.md`, 2,
  *How the host hears it*), `false` where the agent asked nothing.
- **Its own, never an older one's:** a newer offer for the same exit
  supersedes the standing one with its own `wake`. A delivery whose
  commit and documents are the standing offer's, its `wake` another, is
  no match for *The same offer again* (`offers.md`, 2): it makes a new
  offer, so the chat changes its mind by delivering again. An offer made
  again by code (`offers.md`, 3.1, step 2) keeps its `wake`, as it keeps
  its words: it is the same delivery, read at its way's new revision.
- **In its prompt** (`offers.md`, 2, *Its prompt*): an offer whose
  `wake` is `yes` ends its prompt, after its spend where it names one,
  with `The chat wakes when it lands, or when it won't.` for a landing
  exit, and `The chat wakes when what lands first lands, or when it
  won't.` for an offer that lands first; a delegate exit's that lands
  nothing first says nothing of it. The stock `land`'s: `It lands after
  CI, once up to date. The chat wakes when it lands, or when it won't.`
  So every view that draws an offer shows the choice with no field of
  its own: `task show`, `offer list`, Needs you, and the terminal's and
  the browser's offers.

## 3. Carried by the change

- **The copy's change keeps it:** beside the change and the offer it
  lands (`offers.md`, 3.1, *Linked*), the copy's record keeps `wake`,
  an option of an instant: when the change took an offer that asked,
  none where that offer asked nothing. It is set in the decision that
  links the change to the copy, from the accepted offer: a landing
  exit's opening (`offers.md`, 3.1, step 4) and an offer that lands
  first opening its landing change (`offers.md`, 3.4, step 2). An offer
  that lands first and finds its landing change live, opened from that
  same offer, finds it set as that offer set it.
- **A repair's offer moves it:** a repair's offer accepted for the
  change (`offers.md`, 3.1, step 3; 5, *Accepted*) carries its own
  `wake` on its update, and the change takes it, as it takes the
  repair's commit and offer number, in the decision that applies the
  update, its instant then; an update refused or stale leaves the
  change's as it was. So the choice that counts is the one of the offer
  whose commit the change lands.
- **Read at its end,** in the decision that ends the change, and never
  after: the change is unlinked or landed (`offers.md`, 6).

## 4. Woken by its end

- **Its lines** are `following.md`, 3's for the chat's own change:
  landed, ``Your work landed: task T, `TITLE`, into BRANCH at COMMIT
  (offer K).``; ended unlanded, ``Your work won't land: task T,
  `TITLE`, ENDING (offer K).``. Each is a line of its own and a quiet
  holding of its work, as every line is (`following.md`, 3; `holdings.md`,
  2 to 4).
- **Its class, by the choice:** where the change's `wake` is set, its
  line is news of class *wakes* (jig's `domain/tasks/messages.md`, 1
  and 3), which the chat's wake policy, jig's default, wakes on at once
  (`../../protocol/configuration/stock.md`, 3); where none, *kept*, as
  every other line of its work. A waking line merged with the copy's
  other news past the inbox's room keeps its wake (jig's
  `domain/tasks/messages.md`, 2, *merged*), and its holding keeps its
  words.
- **Refused, cancelled or failed** each ends the change unlanded, so
  each wakes a chat that asked. A red CI or a review asking for changes
  ends nothing: it holds the change for the chat and asks its person, as
  `offers.md`, 5 has it; their yes wakes the chat, and its wait stands
  (5).
- **Once:** one line is one message. A run it wakes takes it at its
  turn's fence; a run live as the change ends is relayed it, as a
  message its policy lets wake it, and reads it at its next turn; a run
  that parks without reading it leaves it to wake the chat once more,
  then. A message taken wakes nothing after, and its holding is quiet
  and settled as it is heard (`holdings.md`, 4), so nothing reminds the
  chat of it.
- **Never a closed chat:** from the decision that begins its close
  (`README.md`, 5) the forge tells it nothing of its change, as no news
  of its copy (`offers.md`, 5, *Closing the chat*), and jig starts no
  run of a closing or ended task. So an end after the close wakes
  nothing.
- **The timeline** draws the line as it draws a kept line of its work;
  its class says only whether it wakes.

## 5. The wait its person reads

- **Reported by the forge** on jig's record of the chat's waits, as it
  reports a procedure's (jig's `domain/engine/waits.md`, 6;
  `../forge/waits.md`, 2): while the copy's change is live and its
  `wake` set, one `step` wait, its step `its offer's landing` and its
  thing the offer K (`../forge/waits.md`, 3), its *since* the change's
  `wake` instant, with no bound, *behind task C*, C the change's task,
  whose own waits bound it. The forge reports it as the change takes or
  moves its `wake` (3), an empty report as the change ends or its `wake`
  clears, and again after each start for each copy whose change is live
  with its `wake` set (`../forge/waits.md`, 10).
- **Listed while the chat parks:** jig lists a task's reported waits
  while it is idle, its run parked, in place of its `news`, its live
  delegates beside them (jig's `domain/engine/waits.md`, 4); a working
  chat waits on nothing. So the line's first wait names it, and what the
  chat waits on says so (jig's `domain/engine/views.md`, 3).
- **Read wherever a chat's waits are:** `task show`'s `waiting on:` and
  `waits:`, `step at its offer's landing: offer 1 · since … · no bound:
  behind task 812 · hears you`; the project's waits; and the terminal's
  waiting row and the browser's status line, `Waiting on offer 1 to land
  · 2 min` (`../../client/tui/pages/waiting.md`, 3, *Its offer's
  landing*).
- **Why jig's record:** it is the one record of what a task waits on
  (jig's `domain/engine/waits.md`, 1), which `task show`, the waits page
  and a line's first wait all read; the forge knows this wait as it
  knows a procedure's. *Turned down:* the copy read carrying the wait for
  the clients to draw beside jig's, which would leave `waiting on: news`
  beside it in `task show`.

## 6. The agent is told

- **The field's line,** smith's line for a contract's field (smith's
  `protocol/charter.md`, 2.1), which the `deliver` tool's schema and the
  run's prompt print beside the field (smith's `protocol/llm.md`, 3):
  ``yes wakes you once this offer's change lands, or ends without
  landing. Give it when your turn ends with a next step that needs the
  landing, and say in your closing words that you will carry on once it
  lands.``
- **The charter's words** (`README.md`, 4, *Its words*): where your turn
  ends with a next step that needs your offer to land, such as offering
  the milestone once it has landed, deliver with `wake` `yes`; then say
  in your closing words that you will carry on once it lands, never
  asking your person to tell you when it has.

## 7. Upgrades

- **An offer the build before kept** has no `wake`: an added member,
  `false`, so it reads as off, and its prompt stays as kept until it is
  offered again (`offers.md`, 8, *The prompt without its question*).
- **A copy's change** of the build before has no `wake`, none, so its
  end is told kept; a repair's update of the build before carries
  `false`. The landing news a build before kept stays in its inbox as it
  was, kept.
- **The worker wire:** a delivery's `wake` rides the push's ask with a
  default, `false`, and a chat's assignment of this build carries what a
  worker of the build before can't keep, so its runs wait for a worker
  that reads `wake`, as for the goals file (`offers.md`, 8, *Workers*).
- **smith's field line** is an added member of a contract's field, none;
  a worker or an agent whose layout lacks it is sent the charter without
  it, the field described as before.
- **The chat's wait** is a report jig keeps in memory alone: nothing is
  stored, and a forge of the build before reports none.
- **Clients:** nothing on their wire moves: the prompt is text, and the
  wait is jig's record, its step and thing codes the client vocabulary's
  (`../forge/waits.md`, 3), printed as their numbers by a client that
  doesn't know them.

## 8. Testing

Focused: the worker's and the forge's tests; the engine's domain world
(`temper/tests/engine/domain/`); temper-client-tools' and the views'
tests; smith's for the field's line.

- **The choice:** `yes`, `no` and left out each kept; another value
  refused with nothing published; superseded by a newer offer with its
  own; the same commit and documents with another `wake` a new offer;
  offered again by code keeping it; each prompt form word for word, and
  none for a delegate exit that lands nothing first.
- **Woken:** an offer that asked lands, and the chat wakes once, its run
  carrying the landing line word for word; one that didn't ask lands,
  and the chat stays asleep, its line kept; one that asked whose change
  is cancelled, or refused by the finish job, wakes the chat with its
  line; an older offer that asked superseded by a newer that didn't, the
  newer accepted, and the reverse, each waking by the newer's choice; a
  repair's offer moving the change's choice; a chat running as it lands
  relayed the line and woken no second time; a closing chat woken by
  nothing.
- **The wait:** reported as the change takes an offer that asked,
  cleared as it ends, reported again after a restart; listed while the
  chat parks and not while it works; `task show` printing it; the
  terminal's row and list and the browser's status line saying it.
- **The agent told:** the field's line in the `deliver` tool's schema
  and the prompt; the stock charter's words.

## 9. Later

- **Its next step on the offer:** the agent naming what it will do once
  the offer lands, shown in its wait and its line, beside `wake`.
