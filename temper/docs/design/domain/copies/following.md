# A chat following its work

2026-11-30. How a chat holding a copy (`README.md`) follows the work its
offers started (`offers.md`, 3.2 and 3.3): what it hears of that work,
how it answers its work's questions and asks its person by a card of
its own, when its person is attending it, and what its person reads of
it. Written from `../../draft/one-door.md`, 6, and the reads its
section 8 draws from. Revised on 2026-12-04 from
`../../draft/autonomy-dial.md`, 5.2. Revised again on 2026-12-06 from
`../../draft/answered-where-asked.md`, 4 to 7, so that a question of
its work is the chat's to answer, as a goal's builders' questions are
the goal's (4 and 5); and on 2026-12-13 so that the chat hears its own
change's end in the same lines, woken by it where its offer asked
(3; `wake.md`).

## 1. In one page

- **Its work** is each work an accept of its offers started, its root and
  the tasks beneath it, from the accept until the work ends or the chat
  closes (2).
- **It hears its work:** a landing of its work into its base and a red
  its work's goals record or end are news in its timeline, each kept for
  its next turn; its work's questions and their answers reach it as a chat's
  delegates' do today (3).
- **It answers its work's questions** (4): each is the chat's, never in
  its person's inbox. It judges one by `decided`, naming it by
  `answers`, judged for its person by the asker's way's classes; where
  that says decided, the chat's answer to that question alone is made in
  the same decision, and listed in Decided for you.
- **It asks its person by a card of its own** (5): where it says ask,
  the forge has jig make the chat's card, a person task beneath it
  asking the chat's question, its pick recommended. The person's answer
  wakes the chat, which answers the asker in its own words. The card
  ends with its question; the chat's close cancels it and makes every
  question the chat holds its person's.
- **Attended** while a client has the chat open, by a lease the client
  renews, held in memory (6).
- **What its person reads:** each work's state on the chat's copy read
  and `temper ctl task show`, its watch delivered again as the work
  moves, every standing offer of theirs in one document for Needs
  you, and every chat of theirs with its work in one read and watch for
  Where you left off; `temper ctl inbox` and `temper ctl decided` draw
  Needs you and Decided for you from them (7).

Only a chat holding a copy follows work: the chats today's pages start
hold no copy, start no work by an offer, and run as before.

## 2. Its work

- **A root** is the task an accept started for an offer, the offer's
  `started` (`offers.md`, 3.2, *Linked*; 3.3): a change, a goal or a
  milestone. The chat's work is every root its copy's record names, and
  every task beneath one, live or ended.
- **Found from the task:** a task is of the chat's work where it, or a
  task its requesters lead up to, is a root the copy's record names; the
  forge reads it so from the core's live tasks.
- **A closed chat follows nothing:** its work's requester is its person
  (`README.md`, 5), and the work is theirs, as any start of their own.

## 3. Hearing its work

Each is news the forge tells the chat (jig's `NewsClass::Kept`): a line in
its timeline, read at its next turn, never waking it. A chat is woken
for its work as it is today: by its delegates' results and questions and
its person's answers to them (jig's `domain/tasks/messages.md`, 3); and
by its own change's end where the offer it lands asked (*Its own
change*, below; `wake.md`, 4).

- **Every line read:** each is news of its own (jig's
  `domain/tasks/messages.md`, 2, *each*), an event and not a hint to
  read afresh, so the chat's next turn reads every line its work sent
  since the last, oldest first, while its inbox has room for them; past
  that room a line merges as news does, the newest standing, and the
  timeline keeps each still.
- **Every line heard:** each line is also a quiet holding, `work line
  K`, settled as it is heard (`holdings.md`, 2 to 4): it wakes nothing,
  and the chat's next turn hears it from its page or its brief's *What
  you hold* even where its news merged away.

- **A landing:** a change of its work merged into its base, the
  repository's landing branch, a goal's landing included and a goal's
  own changes into its branch not: ``Your work landed: task T, `TITLE`,
  into BRANCH at COMMIT (offer K).``, T the change's task, TITLE its
  title, COMMIT the merge commit's 12 hex digits.
- **Its own change:** the change an accept of its offer opened into its
  base (`offers.md`, 3.1 and 3.4), linked to its copy though no root of
  its work (2), is heard by lines of the same form: its landing by the
  landing line above, K the offer its copy's record names; its end
  without landing by ``Your work won't land: task T, `TITLE`, ENDING
  (offer K).``, ENDING `failed: WHY`, WHY its ending's words, the finish
  job's refusal among them (`offers.md`, 3.1, step 5), `was cancelled`,
  or `ended with nothing to land: WORDS`. Each is a line of its work
  for hearing, and wakes the chat where its offer asked (`wake.md`, 4).
- **A red:** recorded or ended by a goal of its work (`../forge/reds.md`,
  3): ``Your work's goal T recorded red KEY at COMMIT (offer K): WHY``,
  and ``Your work's goal T ended red KEY (offer K): WHY``.
- **A question and an answer:** its work's root's question to its
  requester, and a milestone's goal's passing the milestone (jig's
  `domain/tasks/gatherings.md`, 4), reach the chat as its delegates'
  questions do, and are the chat's to answer (4 and 5); a question
  deeper in its work goes to its asker's requester, never the chat.
- **Bounded:** each line within the core's message bound, TITLE, WHY and
  WORDS cut at a character's boundary to fit, the rest whole.

## 4. Answering its work's questions

- **Its own:** a question of its work asked of the chat, passed up to it
  by a change (`../forge/change/questions.md`, 1) or a milestone (3), or
  offered to it past a bound, is the chat's: temper lists the chat's
  charter, 17, in jig's `answering_charters` (jig's
  `domain/people/cards.md`, 2), a constant of temper's code. It wakes
  the chat as its delegates' questions do; its person's inbox holds no
  entry for it, and their answer by its number is refused. The chat
  answers it, by `decided` (below) or by `message` in the answer form,
  or asks its person by its card (5).
- **`decided`'s `answers`** (`../agent/tools.md`, 7): an optional
  number, a question open in the calling chat's inbox, from its work. A
  call with it is judged as any call (`../forge/attention.md`, 5 and 6),
  with these in place of the caller's own:
  - *the person:* the chat's;
  - *the classes:* the asker's work's way's (`../ways/README.md`, 8),
    else the project's, so the strictest of the way's, the path rules'
    and the kinds that always ask decides (`../../draft/what-reaches-you.md`,
    2, 4 and 7);
  - *`always`:* where the asker's words or the chat's hold `Asks: always`.
- **Its brief lists each question's items:** a chat's brief has "What
  may be decided for your person" (`../forge/attention.md`, 5, *The
  items a run may name*), its items with words grouped by the table
  that judges each question open in its inbox that `answers` would take
  as the brief is gathered, none of the refusals below holding: the
  asker's work's classes, else the project's, a group a table, under
  its questions' numbers. So the chat names `under` from its question's
  group. The questions are jig's, each with its number and asker, read
  as the brief is planned (jig's `domain/engine/vocabulary.md`, 2.3); a
  question reaching the chat while it runs is listed at its next brief.
- **Refused, nothing judged and no row,** each naming why, first that
  holds: a caller that isn't a chat holding a copy, ``answers: only a
  chat answers its work's questions``; a question not open in its
  inbox, ``answers: question N is not open in your inbox``; one whose
  asker isn't of its work (2), ``answers: question N is not from your
  work``; one a card of the chat's asked about, its record standing (5,
  *Its record*), ``answers: question N was judged by your call
  already``, so a question is judged once. The `decided` rows, bounded
  and aging out, are not read for it.
- **Decided:** the decision that writes the row makes the chat's answer
  to that question, its words the taken option, a blank line and the
  call's `why`, admitted as the chat's (jig's `domain/people/cards.md`,
  2): the asker hears it as its requester's answer, and the question
  never reaches the person. Nothing broader: the answer settles that
  question alone, and grants nothing for the next. The call answers
  ``Decided: your answer TOOK went to task T's question N.`` Where the
  question was answered meanwhile, no answer is made, the row stays, and
  the call answers ``Decided, but question N was answered meanwhile.``
- **The row** (`../forge/attention.md`, 5, *Its row*) keeps what it
  answered, `answered`, an option `= none` of `{ asker, question, head }`:
  the asking task, the question's number and, where the asker is a
  change, the head it had pushed when the call was judged, none
  otherwise. In Decided for you a row whose task is a chat and whose
  `answered` is set is the chat's, "from your chat".
- **Overturned** as any row (`../forge/attention.md`, 5): the client's
  words go to the chat while it lives, which tells the asker in its own
  words (its charter, below); once the chat is closed, to the row's
  asker, the work, as they did before (`../../draft/answered-where-asked.md`,
  4.7). The words to a chat are `../../client/pages/home-decisions.md`,
  1's.
- **Its own `message` answer** to such a question is admitted as any
  holder's: it answers so once its card is answered, or wherever it
  answers in its own words.
- **Its charter,** `chat`, charter 17
  (`../../protocol/configuration/stock.md`, 2), says, in
  `../../draft/answered-where-asked.md`, 4.8's words: a question from
  your work is yours to answer; call `decided` with `answers` naming it
  first, its `under` from that question's group in your brief's "What
  may be decided for your person"; on Decided your answer has gone to the asker; on Ask your
  question has gone to your person as a card, your choice recommended,
  so ask them nothing else about it here; once they answer, answer the
  asker with `message` in the answer form, their decision first, then
  what it means for the work, in your own words; a reminder of that
  question while your card waits needs nothing more; where no card was
  made, answer it yourself or ask your person here; and if your person
  overturns your answer, tell the asker in your own words.

## 5. Its card

A question of the chat's work that the chat may not decide climbs one
boundary: the chat asks its person a question of its own, in its own
words, and answers its asker once it has the reply
(`../../draft/answered-where-asked.md`, 2 and 4).

- **Made in the call's decision:** a call with `answers` judged ask has
  jig make the chat's card for that question (jig's
  `domain/people/cards.md`, 3), with the forge's words (below), in the
  call's decision: person task P beneath the chat, addressed to its
  person, linked to the question, the question's escalation link set to
  P and the question deferred until P's end, its words ``asked your
  person as task P``. The call answers ``Ask: REASON. Your question
  waits for your person as task P; once they answer, answer question N
  with `message`, in the answer form.``, REASON from its reach as any
  call's (`../forge/attention.md`, 5). Its stored outcome is
  `DecidedFeedback`'s added variant `carded`, naming the question and
  P. The asked row keeps no choice of the chat's: the card holds it.
- **Refused by jig,** nothing made: the call answers ``Ask: REASON. No
  card was made: WHY; answer question N yourself, or ask your person
  here.``, its stored outcome the added variant `uncarded`, naming the
  question and the refusal:

  | jig's refusal | WHY |
  |---|---|
  | `no_person` | `your chat has no person to ask` |
  | `closing` | `your chat is closing` |
  | `held` | `your chat is held` |
  | `not_open` | `question N is no longer open` |
  | `not_held` | `question N has passed on from you` |
  | `linked` | `you have asked above about question N already` |
  | `room` | `there is no room for another task beneath your chat` |

- **Past the project's bound,** a call with no row to erase keeps no row
  (`../forge/attention.md`, 5) and makes its card all the same: the
  card's record holds its reach.
- **Its words,** the line form (`../agent/agents.md`, 2, *A question's
  line form*), made by the forge from the call:
  - its first line is the call's `question`, its line breaks made
    spaces;
  - its context is the call's `why`, a blank line, then `Your work
    asks: ` and the asker's question's first line, cut at a character's
    boundary to 400 bytes. That line ends the context, so no line of
    `why` is read as a trailing line;
  - its choices are a `Choice:` line per option, its line breaks made
    spaces: `took` first, ending ` (recommended)`, then the others in
    the call's order;
  - its contract is jig's, a report of 4096 bytes.
- **Its record:** the forge keeps, per card, `ChatCard { chat, card,
  asker, question, reach }`, stored in its family (8), from the decision
  that makes the card until its question is settled or ends, or the
  chat's close begins (`README.md`, 5), dropped in that decision. It
  gives the card's why line and path (7), so a `decided` row refused for
  a full list, or aged out, takes nothing from the card, and it judges
  the question once (4), after its card has ended too. One stands per
  question at most, so the records are bounded by the questions the
  chat holds.
- **Its person's answer:** they answer the card on Needs you, or inline
  in the chat while they attend it (6); inline answers the card, the
  same act, not words in the conversation. Its result wakes the chat as
  a delegate's result does, with its deferral's met entry (jig's
  `domain/tasks/deferrals.md`, 5). The chat answers the asker with
  `message`, in the answer form: the decision first, then what it means
  for the asker's work, in its own words. The person's own words stay
  on the card for whoever reads it, and never travel beside the chat's
  answer (the user, 2026-12-06).
- **Answered in conversation instead:** where its person answers in the
  conversation while the card waits, the chat may answer the asker from
  those words; its answer settles the question, which cancels the card.
- **Declined:** a card its person says can't be done fails with their
  reason. The chat hears it, and answers the asker with that reason or
  asks its person in the conversation; it makes no second card, its
  call refused as judged (4).
- **First commit wins:** the question settled first cancels its card in
  that decision, and a later answer to the card is refused as ended;
  the card answered first reaches the chat, which answers the question
  (jig's `domain/people/cards.md`, 4).
- **One question climbs at a time:** while the card waits, the
  question's escalation link holds its bound (jig's
  `domain/tasks/deferrals.md`, 6.2), so the person is never asked it
  beside the card; once the card ends with the question open, its bound
  counts `waits.question` afresh.
- **The person as the fallback:** a question the chat leaves unlinked
  past `waits.question`, never judged or its card ended, is offered on
  as any question past its holder's bound (jig's
  `domain/tasks/messages.md`, 2): the next task above that may decide,
  then the person, either answering it, the first answer settling it.
  A held chat, for its funds, its run's failures past their tries or
  any other cause, keeps its work's questions: its person hears of the
  hold, a release lets the chat answer, and the bound offers on a
  question left unlinked (the user, 2026-12-06).
- **Its close:** in the decision that begins it (`README.md`, 5), each
  of its cards is cancelled and every question it holds becomes its
  person's, as its asker wrote it (jig's `domain/people/cards.md`, 5),
  and the forge drops its card records.
- **Its builder judged for its person:** a change its offer started, of
  a way of the project's own `ways.toml`, has its builder's `decided`
  judged for the chat's person by that way's classes
  (`../forge/attention.md`, 5, *The caller's person*), so on
  `hands-off` the builder decides what `ask` classes, and nothing
  reaches the chat or its person: no card at all.
- **Read beside the work:** the card is a person task in words on Needs
  you, its why line and path drawn from its need's part, which carries
  the card's record (`../../client/forge/parts.md`, 3, `NeedPart`;
  `../../client/pages/needs-you.md`, 1.2); the chat's copy read counts
  it for its work (7).

## 6. Attended

- **`Attend { chat, leave }`** (`../../client/forge/records.md`, 6),
  admitted for the chat's person alone, else refused unknown; `leave` a
  bool `= false`. In the decision the forge keeps the pair of party and
  chat attended until the decision's wall plus 90 seconds
  (`ATTEND_LEASE`), or forgets it where `leave`, and marks the chat's
  copy subject and the party's `offers` subject (7) where attended
  changed. A client renews it every 30 seconds while the chat is open,
  and leaves as it closes it.
- **Held in memory,** never stored, at most 64 chats a party, the
  oldest lease dropped first: a restart starts with none, as jig's
  watches do, and a client renews within the lease. A lease past its
  wall reads as not attended at the next read or mark.
- **Nothing decides by it:** it is a fact for the clients, which draw a
  chat's card and offers inline while attended and on Needs you
  while not (`../../draft/one-door.md`, 6 and 8). The terminal attends
  a chat in its own copy while it is on screen
  (`../../client/tui/pages/copy.md`, 8); the web sends none yet.
- **`temper ctl chat attend CHAT [--leave]`** sends one
  (`../../client/ctl/tools-acts.md`, 1).

## 7. What its person reads

- **A work's state,** one per root, on the chat's copy record on the
  client wire (fields added, version frozen) and printed by `temper ctl
  task show` under its offer: the first that holds of
  - `landed`, `failed`, `cancelled`: the root ended so;
  - `asks you`: a card of the chat's about a question of its work waits
    for the person (5), or a question of its work does, offered to them
    past the chat, or a hold, escalation or proposal of its work waits
    for them;
  - `in review`: its change into the base waits for a review or a
    person's approval (`../forge/change/gates.md`);
  - `landing`: its change into the base is live;
  - `waiting`: it waits on the chat's own change (`offers.md`, 3.2);
  - `working`.
  Beside it: its root's title, cut at a character's boundary to 240
  bytes; for a milestone, its goals made and landed; its open reds;
  its questions waiting for the person, each by its asker and number,
  with the chat's card that asks about it where one waits (5); and the
  count of rows answered for the person from the chat (4). The read
  counts the chat's cards, person tasks it skips otherwise, by their
  card link (jig's `domain/people/cards.md`, 3).
- **Marked as its work moves:** a decision that changes a fact a work's
  state or what is beside it reads marks the chat's copy subject, so its
  `Copy { task }` watch is delivered again (`README.md`, 6): a task of
  its work made, saved in another phase, held, released or ended; a
  question, escalation or proposal of its work opened or settled; a
  card of the chat's made or ended (5); its
  change's review or landing moving; a milestone's goal made or landed;
  a red recorded or ended by a goal of its work; a row answered from
  the chat written, overturned or erased.
  The chat is found as hearing finds it (3), and for a task ending, or
  a row erased, before the decision forgets what found it. The chat's
  own task saved in another phase, or its close begun (`README.md`, 5),
  marks it too, and the `offers` subject of its person. Marks are
  coalesced per decision, as every subject's are; a closed chat's are
  none.
- **The chat's own state** stays `offers.md`, 7's, with `attended` (6).
- **Every standing offer of a person's,** the subject `offers` of the
  party's own scope, one number outside the task numbers as `dismissed`
  is (`../forge/attention.md`, 1), each watcher's own rows: for each live
  chat holding a copy whose requester is the watcher, its close not
  begun (`README.md`, 5), each standing
  offer (`offers.md`, 2), its chat, number, way, title, prompt and the
  chat's `attended`; the newest 64, with `cut`. Marked as an offer is
  kept, superseded, started or retired and as attended changes. `temper
  ctl offer list [--project PROJECT]` prints it
  (`../../client/ctl/tools-reads.md`, 1).
- **Every chat of a person's, with its work** (`../../draft/one-door.md`,
  8.1, *Where you left off*): the read and the subject `chats`, one
  number outside the task numbers as `offers` is, each naming a project
  or none (`../../client/forge/records.md`, 6), so that a client holds
  one watch for all its rows, never one per chat.
  - *Its rows are the reader's own:* each live chat holding a copy whose
    requester is the reader, its close not begun (`README.md`, 5), in
    the project named, or where none is, in any project open in the
    reader's frame, as `offers` finds them. A project named where the
    reader has no role is refused. Another person's chats are never
    rows, and a chat of today's pages, holding no copy, is none: those
    stay jig's task list's (`../../client/tui/pages/launchpad.md`, 2).
  - *Each row:* the chat, its project, its title, cut at a character's
    boundary to 240 bytes, its last activity (jig's
    `domain/tasks/README.md`, 3), its copy's state and its change, as
    its copy read gives them (`README.md`, 6), and its work as the copy
    read gives it, each root's state and what is beside it (*A work's
    state*), read for the chat's person, who is the reader: its last
    16 roots in that read's order, the row's `cut` saying older ones
    were left out.
  - *Ordered and bounded:* newest activity first, ties by the lower
    chat number, as jig orders tasks by activity; the first 32 rows are
    kept, and `cut` says more were left out.
  - *Marked as they change:* wherever a chat's copy subject is marked
    (*Marked as its work moves*; `README.md`, 6), its copy's record
    made or saved and its close begun among them; at each save of a
    chat's own task in the core, which moves its title, phase or last
    activity; and where a root of its work has its words amended. Marks
    are coalesced per decision, as every subject's are.
  - *Nothing stored:* the rows are joined at each read and delivery
    from the copies' records, the core's tasks and the person's inbox,
    as the copy read joins one chat's.
- **Decided for you:** the `decided` document's `Decision` and `Asked`
  each gain `answered` (4), an option `= none`
  (`../../client/forge/records.md`, 6); an asked row of the chat's keeps
  no choice of its own, the card holding it (5).
- **Needs you through `temper ctl inbox`**
  (`../../client/ctl/tools-reads.md`, 1), a client's join of the reads
  above, adding none: a chat's card as any person task in words, with
  the question it asks about under it, `asks about task T's question
  Q`, from its need's part (`../../client/forge/parts.md`, 3); after
  the needs, each standing offer of the `offers` subject whose chat
  isn't attended, with the line that accepts it. An attended chat's
  offers are drawn inline by the client open on it (6), so they are
  left out; its cards stay, being the person's inbox.
- **Decided for you through `temper ctl decided`**
  (`../../client/ctl/tools-reads.md`, 1;
  `../../client/ctl/tools-acts.md`, 1): `decided list` prints a
  project's `decided` document, a row answered from a chat marked so;
  `decided overturn` sends `Overturn` and, once answered, the words a
  page sends (`../forge/attention.md`, 5): for a chat's row, to the
  chat while it lives, else to the row's asker; for any other row, to
  its task (4, *Overturned*).

## 8. Upgrades

- **Nothing to convert:** a row of the build before has no `answered`;
  a copy record has no work's state until read afresh; leases start
  empty. An inbox message of the build before is no *each* news, its
  added member's default, and merges as before.
- **The suggestion's tombstones** (`../../draft/answered-where-asked.md`,
  6): the store's `Decided` row's `suggestion`, the client wire's
  `Asked`'s `suggestion` and `CopyWorkQuestion`'s `suggestion` are each
  dropped by its tombstone (`skein/docs/design/data/codec/README.md`,
  3), with the records only they named; an asked row keeps `answered`.
  A client of the build before reads the dropped fields as none.
- **Stored variants stay readable:** a retained call's answer keeps its
  variant, `DecidedFeedback`'s `suggested` among them, and renders its
  words as before; `carded` and `uncarded` are added variants. A chat's
  run adopted across the upgrade reads its retained replies as they
  were, and its next call gets the new outcome and its words.
- **Questions in flight:** a question stored as its person's, in their
  inbox or held for the chat, stays theirs, a held one in their inbox
  at the upgrade (jig's `domain/people/cards.md`, 6); one asked after
  it is the chat's.
- **The card's record** is an added row of the forge's family, so a
  store of the build before holds none, and no card is read as standing.
  An older client draws a card as any person task in words.
- **The host tools' contract moves by one** for `decided`'s `answers`,
  with its kept text and the adapter handing an older call on unchanged
  (`../agent/tools.md`, 7, *`findings` moved the host tools' contract*).
- **A worker and a client of the build before** read the added fields
  as absent; `Attend`, the `offers` subject and the `chats` read and
  subject are new requests a client of the build before never sends.
  The `chats` rows store nothing, so they bring no store layout.

## 9. Testing

Focused, in the engine's world and the forge's; temper-client-tools' tests.

- **Hearing:** a hand-over's landing, a goal's landing and a milestone's
  goal's landing each a line, word for word; the chat's own change's
  landing, failure, cancel and end with nothing to land each a line,
  word for word; a goal's change into its
  branch none; a red recorded and ended; none to a chat of today's
  pages; none after the close. Two lines sent between turns both read
  by the next, in order; past the inbox's room, merged.
- **Answering:** each refusal in order, the judged-once refusal after
  the question's card has ended too; decided, the asker answered by
  the chat in the same decision, no inbox entry, the row's `answered`;
  the asker's way's classes, not the chat's, judging; answered
  meanwhile; the chat's own `message` answer reaching the asker.
- **Its card** (`../../draft/autonomy-dial.md`, 5.3's second walk, the
  `change` walk, under its section 3's file; `../../draft/answered-where-asked.md`,
  9, part 5): on `as-set`, the builder's `dependency` call asked and
  its row kept, its question passed up to the chat, no need; the chat's
  `answers` answered ask: one need, the chat's card, in that decision,
  its recommended choice the chat's `took`, its words word for word and
  the call's answer naming P; the person's answer waking the chat,
  whose `message` answer reaches the builder through the change; no
  second need past `waits.question` while the card waits; each
  refusal's words; a call past the project's bound making its card,
  its record holding the reach. On `hands-off`, the builder's call
  decided and listed, no card at all. The chat closing with a card
  open: the card cancelled and the question its person's, in the
  close's decision. Each card made or ended marking the chat's copy
  subject.
- **Its charter:** the stock `chat` charter's words (4, *Its charter*).
- **Attended:** admitted for the person, refused for another; renewed,
  lapsed, left; none after a restart.
- **Reads:** each work state, `asks you` while a card waits; `offer
  list`; `task show`'s card under its question.
- **A person's chats:** rows across two projects and for one, newest
  activity first; the cut past 32 rows; each field of a row from a chat
  with its change, a goal and a milestone; the watch delivered again as
  a goal lands and as a question is answered; another person's chats
  never rows, and a project the reader has no role in refused.
- **Marked:** a `Copy` watch delivered again as its work's state moves,
  for each kind of fact 7 names, a work's task ending among them, and
  none for a closed chat; a close begun marking the copy and the
  person's `offers`, its offers gone from them and its accepts refused.
- **Through `temper ctl`:** `inbox` with a chat's card naming its
  asker's question, and an unattended chat's offers after the needs,
  none of an attended one's; `decided list` marking a chat's row;
  `decided overturn` of a live chat's answer reaching the chat, and of
  a closed chat's reaching its asker.

## 10. Later

- What a push and the digest do while a chat is attended
  (`../forge/being-told.md`).
- A card's path in `temper ctl inbox`, which prints the asker's
  question under it and no path (7).
- The pages' drawing of all of it, the user's design of the terminal and
  the web (`../../draft/one-door.execution.md`, C5 and C6).
- A chat answering from what its person already said, citing where in
  its conversation they settled the choice in place of asking again
  (`../../draft/answered-where-asked.md`, 10).
