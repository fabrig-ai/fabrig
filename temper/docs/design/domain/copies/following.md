# A chat following its work

2026-11-30. How a chat holding a copy (`README.md`) follows the work its
offers started (`offers.md`, 3.2 and 3.3): what it hears of that work,
what it may answer for its person and what it only suggests, when its
person is attending it, and what its person reads of it. Written from
`../../draft/one-door.md`, 6, and the reads its section 8 draws from;
revised 2026-12-04 from `../../draft/autonomy-dial.md`, 5.2, so that a
question of its work waits for its judgement before it reaches its
person (5).

## 1. In one page

- **Its work** is each work an accept of its offers started, its root and
  the tasks beneath it, from the accept until the work ends or the chat
  closes (2).
- **It hears its work:** a landing of its work into its base and a red
  its work's goals record or end are news in its timeline, each kept for
  its next turn; its work's questions and their answers reach it as a chat's
  delegates' do today (3).
- **It answers only what code lets it:** `decided`, naming the question
  by `answers`, judged for its person by the asker's way's classes; where
  it says decided, the chat's answer to that question alone is made in
  the same decision, and listed in Decided for you (4).
- **It judges first** (5): a question of its work is held for its
  judgement, out of its person's inbox, for up to 10 minutes; where it
  says ask, the call's options, the one it would take and why are kept
  beside the question, which then enters its person's inbox, one card
  from the top of its chain; a chat that can't judge it, closing,
  held or past the bound, leaves it to its person with no suggestion.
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
its person's answers to them (jig's `domain/tasks/messages.md`, 3).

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
- **A red:** recorded or ended by a goal of its work (`../forge/reds.md`,
  3): ``Your work's goal T recorded red KEY at COMMIT (offer K): WHY``,
  and ``Your work's goal T ended red KEY (offer K): WHY``.
- **A question and an answer:** its work's root's question to its
  requester, and a milestone's goal's passing the milestone (jig's
  `domain/tasks/gatherings.md`, 4), reach the chat as its delegates'
  questions do, and its person's answer as the notice they do today; a
  question deeper in its work goes to its asker's requester, never the
  chat.
- **Bounded:** each line within the core's message bound, TITLE and WHY
  cut at a character's boundary to fit, the rest whole.

## 4. Answering what code lets it

- **`decided`'s `answers`** (`../agent/tools.md`, 7): an optional
  number, a question open in the calling chat's inbox, from its work,
  held for its judgement (5) or already its person's. A
  call with it is judged as any call (`../forge/attention.md`, 5 and 6),
  with these in place of the caller's own:
  - *the person:* the chat's;
  - *the classes:* the asker's work's way's (`../ways/README.md`, 8),
    else the project's, so the strictest of the way's, the path rules'
    and the kinds that always ask decides (`../../draft/what-reaches-you.md`,
    2, 4 and 7);
  - *`always`:* where the asker's words or the chat's hold `Asks: always`.
- **Refused, nothing judged and no row,** each naming why, first that
  holds: a caller that isn't a chat holding a copy, ``answers: only a
  chat answers its work's questions``; a question not open in its
  inbox, ``answers: question N is not open in your inbox``; one whose
  asker isn't of its work (2), ``answers: question N is not from your
  work``; one an earlier call named, ``answers: question N was judged by
  your call already``, so a question is judged once.
- **Decided:** the decision that writes the row makes the chat's answer
  to that question, its words the taken option, a blank line and the
  call's `why`: the asker hears it as its requester's answer, and the
  question, answered by the chat, never reaches the person or leaves
  their inbox where it was released already (jig's
  `domain/people/README.md`, 5; jig's
  `domain/people/held-questions.md`, 3). Nothing broader: the answer settles
  that question alone, and grants nothing for the next. The call
  answers ``Decided: your answer TOOK went to task T's question N.``
  Where the question was answered meanwhile, no answer is made, the row
  stays, and the call answers ``Decided, but question N was answered
  meanwhile.``
- **The row** (`../forge/attention.md`, 5, *Its row*) keeps what it
  answered, `answered`, an option `= none` of `{ asker, question, head }`:
  the asking task, the question's number and, where the asker is a
  change, the head it had pushed when the call was judged, none
  otherwise. In Decided for you a row whose task is a chat and whose
  `answered` is set is the chat's, "from your chat".
- **Overturned** as any row; the client's words then go to the row's
  asker, the work, not the chat, so they reach it whether the chat is
  open or not.
- **A chat's own `message` answer** to such a question stays refused,
  its person answering in their inbox (`../agent/agents.md`, 2).
- **Its charter,** `chat`, charter 17
  (`../../protocol/configuration/stock.md`, 2), says: a question of
  your work waits for your judgement before it reaches your person, so
  call `decided` with `answers` naming it first, and carry on as its
  answer says; never answer it by `message`; your call's choice and why
  are your suggestion, which your person reads beside the question, so
  ask them nothing else of it (5, *One card per question*).

## 5. Judged before its person

A question of the chat's work reaches its person once, from the top of
its chain, after the chat has judged it (`../../draft/autonomy-dial.md`,
5.2), on jig's hold (jig's `domain/people/held-questions.md`).

- **Held at the chat.** Each question asked of the chat, its work's
  root's, a change's passed up (`../forge/change/questions.md`, 1) and
  a milestone's goal's passing the milestone (3), is held for the
  chat's judgement before it enters its person's inbox: temper lists
  the chat's charter, 17, among the core's question holds with a bound
  of 10 minutes from the asking (jig's
  `domain/people/held-questions.md`, 2), a constant of temper's, as
  the draft gives it. While it is held the chat hears it and is woken
  by it as today, its person's inbox holds no entry for it, its work's
  state doesn't read `asks you` for it (7), and its person may still
  answer it by its number.
- **Decided:** as 4, the chat's answer settles it, and it never reaches
  its person; it is listed in Decided for you, from the chat.
- **Asked, released with its suggestion:** a call with `answers`
  answered ask keeps on its row the call's options, `took` and `why`,
  the chat's suggestion, which an asked row of any other call never
  keeps, and in the same decision the forge releases the question (jig's
  `ReleaseQuestion`, `domain/people/held-questions.md`, 4.1), so that it
  enters its person's inbox with the suggestion beside it. The call
  answers ``Ask: REASON. Your suggestion TOOK waits beside question N
  for your person.`` A call past the project's bound with no row to
  erase keeps none, is answered ask as today, and releases the question
  all the same.
- **Once:** one call judges a question (4), so one suggestion stands
  beside it until the question is answered.
- **Released at once where the chat can't judge it,** with no
  suggestion, by jig: its close begun, by a cancel with a grace or by a
  close moving its work to its person (jig's
  `domain/people/held-questions.md`, 4.3; `README.md`, 5); the chat
  held, for its funds, for its run's failures past their tries, or for
  any other cause (the same, 4.4); and in any case at the bound (the
  same, 4.2). A run that fails and is tried again holds on, since the
  chat may still judge within the bound: the draft's "its run failed"
  is read as a run past its tries (`../../draft/autonomy-dial.status.md`).
  A call refused (4) releases nothing; the bound does.
- **Still the chat's to judge:** a question released without a judgement
  stays open for the chat's `answers` until its person answers it, its
  call judged as any (4); a suggestion then kept stands beside it.
- **One card per question:** the chat asks its person only in its
  conversation, and starts no task, a person task included (`README.md`,
  4), so nothing of the chat's own is refused while it holds a
  question; its charter has it judge a question of its work first and
  ask its person nothing else of it, its call's choice and why being
  its suggestion (4, *Its charter*).
- **Its builder judged for its person:** a change its offer started, of
  a way of the project's own `ways.toml`, has its builder's `decided`
  judged for the chat's person by that way's classes
  (`../forge/attention.md`, 5, *The caller's person*), so on
  `hands-off` the builder decides what `ask` classes and nothing
  reaches the chat or its person.
- **Read beside the question:** the `decided` document's asked rows
  carry the suggestion (7), `temper ctl task show` on the chat prints it
  under the question (7), and the question's card draws its path, each
  node up to the chat and the chat's judgement
  (`../../client/pages/needs-you.md`, 1, *Its path*), from its need's
  part (`../../client/forge/parts.md`, 3, `NeedPart`).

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
  chat's suggestion and offers inline while attended and on Needs you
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
  - `asks you`: a question of its work waits in the person's inbox, not
    held for the chat (5), or a hold, escalation or proposal of its work
    waits for them;
  - `in review`: its change into the base waits for a review or a
    person's approval (`../forge/change/gates.md`);
  - `landing`: its change into the base is live;
  - `waiting`: it waits on the chat's own change (`offers.md`, 3.2);
  - `working`.
  Beside it: its root's title, cut at a character's boundary to 240
  bytes; for a milestone, its goals made and landed; its open reds;
  its questions waiting for the person, each with the chat's suggestion
  where one stands (5); and the count of rows answered for the person
  from the chat (4).
- **Marked as its work moves:** a decision that changes a fact a work's
  state or what is beside it reads marks the chat's copy subject, so its
  `Copy { task }` watch is delivered again (`README.md`, 6): a task of
  its work made, saved in another phase, held, released or ended; a
  question, escalation or proposal of its work opened or settled; a
  question held for the chat released into its person's inbox, in the
  decision that releases it, whatever releases it (5); its
  change's review or landing moving; a milestone's goal made or landed;
  a red recorded or ended by a goal of its work; a row answered from
  the chat, or keeping its suggestion, written, overturned or erased.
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
  each gain `answered` (4), and `Asked` the suggestion, `options`,
  `took` and `why` (5), options `= none` (`../../client/forge/records.md`, 6).
- **Needs you through `temper ctl inbox`**
  (`../../client/ctl/tools-reads.md`, 1), a client's join of the reads
  above, adding none: under a question of a chat's work, the chat's
  suggestion where one stands, from the `decided` document's asked row
  whose `answered` names that asker and question; after the needs, each
  standing offer of the `offers` subject whose chat isn't attended, with
  the line that accepts it. An attended chat's offers are drawn inline
  by the client open on it (6), so they are left out; its work's
  questions stay, being the person's inbox.
- **Decided for you through `temper ctl decided`**
  (`../../client/ctl/tools-reads.md`, 1;
  `../../client/ctl/tools-acts.md`, 1): `decided list` prints a
  project's `decided` document, a row answered from a chat marked so;
  `decided overturn` sends `Overturn` and, once answered, the words a
  page sends (`../forge/attention.md`, 5) to the row's asker where
  `answered` names one, else to its task, so a chat's answer is
  overturned whether the chat is open, closed or ended.

## 8. Upgrades

- **Nothing to convert:** a row of the build before has no `answered`
  and no suggestion; a copy record has no work's state until read
  afresh; leases start empty. An inbox message of the build before is
  no *each* news, its added member's default, and merges as before. A
  question asked before the build that holds them entered its person's
  inbox then and stays there, its line holding none (jig's
  `domain/people/held-questions.md`, 5).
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
  goal's landing each a line, word for word; a goal's change into its
  branch none; a red recorded and ended; none to a chat of today's
  pages; none after the close. Two lines sent between turns both read
  by the next, in order; past the inbox's room, merged.
- **Answering:** each refusal in order; decided, the asker answered by
  the chat in the same decision, no inbox entry, the row's
  `answered`; the asker's way's classes, not the chat's, judging; asked,
  the suggestion kept and read; a second call refused; answered
  meanwhile.
- **Judged first** (`../../draft/autonomy-dial.md`, 5.3, the `change`
  walk, under its section 3's file): on `as-set`, the builder's
  `dependency` call asked and its row kept, its question passed up to
  the chat and held, no need; the chat's `answers` answered ask: one
  need in that decision, the row's suggestion beside it; on
  `hands-off`, the builder's call decided and listed, no question and no
  need. The chat's judgement deciding: the asker answered, no need before
  the bound or after it. The bound: no need a nanosecond before 10
  minutes, one at it with no suggestion, and the chat's later call
  keeping one. The chat's close while it holds one: the need in the
  close's decision. Each release marking the chat's copy subject.
- **Its charter:** the stock `chat` charter's words judge first and ask
  nothing else (4, *Its charter*).
- **Attended:** admitted for the person, refused for another; renewed,
  lapsed, left; none after a restart.
- **Reads:** each work state; `offer list`; `task show`'s suggestion.
- **A person's chats:** rows across two projects and for one, newest
  activity first; the cut past 32 rows; each field of a row from a chat
  with its change, a goal and a milestone; the watch delivered again as
  a goal lands and as a question is answered; another person's chats
  never rows, and a project the reader has no role in refused.
- **Marked:** a `Copy` watch delivered again as its work's state moves,
  for each kind of fact 7 names, a work's task ending among them, and
  none for a closed chat; a close begun marking the copy and the
  person's `offers`, its offers gone from them and its accepts refused.
- **Through `temper ctl`:** `inbox` with a suggestion under a question
  and an unattended chat's offers after the needs, none of an attended
  one's; `decided list` marking a chat's row; `decided overturn` of a
  closed chat's answer reaching its asker.

## 10. Later

- What a push and the digest do while a chat is attended
  (`../forge/being-told.md`).
- A question's path in `temper ctl inbox`, which prints the chat's
  suggestion under it and no path (7).
- The pages' drawing of all of it, the user's design of the terminal and
  the web (`../../draft/one-door.execution.md`, C5 and C6).
