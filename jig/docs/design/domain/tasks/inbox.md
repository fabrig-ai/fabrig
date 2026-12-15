# The inbox

A task's durable inbox: how messages are admitted, held, offered to runs
and read.

## 1. The inbox

- **Durable.** A message is in the inbox once the commit that sent it
  is; it is taken once the commit of the run's turn, the procedure's
  step or the party's view that read it is. A run that dies without
  committing what it read leaves it for the next.
- **Bounded, with every message admitted at one entrance.** An inbox
  holds at most a configured number of messages and bytes, and every
  kind of message is admitted in one of three ways:
  - *room kept:* one result from each live delegate, one answer to each
    open question it asked, one notice with up to 256 bytes of answer
    words for each question it received for its person, one notice of
    up to 256 bytes for each question a procedure task asked it, until
    that procedure's step takes its answer (below), one decision
    on each of its pending
    proposals, and a cancel, its grace's ask to finish taking the same
    room, one ask in a task's life (`changes.md`), so none of them can be
    refused;
  - *merged:* news of one subscription with the news of it already
    waiting, since news is a hint to read afresh; notices likewise; a new
    amendment with one still waiting; timers. A repeat changes nothing:
    news whose class and words are those of its subscription's merged
    message still waiting leaves that message as it was, its number, its
    hits, its age and whether it may wake, and wakes nothing, so an
    owner signalling again what still waits costs nothing
    (`temper/docs/design/draft/hint-backstop.md`, 8);
  - *each:* news its connector gives as an event rather than a hint, for
    a task with nothing to read afresh, a chat hearing its work's
    landings among them (temper's
    `temper/docs/design/domain/copies/following.md`, 3): a message of
    its own, in order, while the inbox has room for it as words would;
    past that, merged as above. News merges into no *each* message, so
    the subscription's other news keeps its one merged slot beside them.
    A connector says *each* on the news it sends, beside its class; the
    inbox keeps it on the message as an added member, none by default,
    so a message of the build before merges as it did;
  - *refused at the sender's entrance:* words and questions, past the
    bound of the inbox that admits them, their reader's where they pass
    up (`messages.md`, 5): a party is told the inbox is full, an agent's tool call
    answers so.
- **Questions outlive their reads.** The asked task keeps each question
  it heard and its first answer in its question positions
  (`../../protocol/store/README.md`, 10.7), untouched by a run's read. Positions
  keep unanswered questions before answered ones; answered positions
  are evicted first, and an unanswered position is never evicted. A
  question past `inbox_messages` unanswered ones is refused at its
  sender's entrance, as words past the inbox's bound are.
- **A procedure's question keeps room for its notice.** A question a
  procedure task asks (`../connectors-procedures.md`, 1.3) is admitted
  only where the asked task's inbox has room for it and for one notice
  of up to 256 bytes: two slots, and its words' bytes and 256, as a
  question received for a person is. The notice's room stays kept from
  the question's admission until the procedure's step that takes its
  answer commits, or the question ends unanswered. That step may spend
  it on one words message to the answer's sender, the question's
  notice, admitted in the kept room and so never refused for the
  sender's inbox; a step that takes the answer and sends no notice
  gives the room back. Why: a procedure relaying the answer on may hold
  it, and its sender must hear so even while its inbox is full or the
  step's own message room is spent (temper's relays,
  `temper/docs/design/domain/forge/change/questions.md`, 1). Where the
  store keeps the room as a fact of its own, that fact is an added
  member with its default, none kept, so a question an earlier build
  admitted keeps no room and its notice is admitted as words are.
- **Open questions stay in front of it.** A question asked of the task
  is open until it hears an answer or the question ends
  (`lifecycle-endings.md`, 1). Read or not, an open question is shown to every
  run that starts from a brief: in its waiting section, with its asker,
  its number and how to answer, unless the run's start carries it as a
  message (../engine/briefs.md, 1.2). Undeferred, it is among
  every run's reasons (`messages.md`, 6). What a run that leaves it open brings on is
  its holding's (`deferrals.md`, 2 and 4; `holdings.md`, 7): unheard,
  its delivery wakes the task as any message's does; heard, it is
  reminded at the park where the stuck check finds the task stuck
  (`stuck.md`, 5), then every 30 minutes while it stays owed
  (`holdings.md`, 6), until its bound; deferred, it wakes nothing until
  what its run named, six hours at most, or its bound.
- **Work handed to it is kept beside the inbox.** A holding, a piece of
  work an owner hands the task, a connector's among them, is kept on the
  task's record, not in its inbox: it takes no inbox room, is never
  merged or refused for room, and reaches runs by its entry until a
  fence hears it (`holdings.md`, 2 to 4). A connector's news about it
  keeps the rules above, `each` among them, unchanged.
- **A question left past its bound passes up**
  (`temper/docs/design/draft/bounded-waits.md`, 4.2). One asked of a task,
  unanswered `waits.question` after its asking, and one waiting at a
  person (`../people/README.md`, 5), unanswered `waits.party` after it
  reached them, each capped by its asker's deadline
  (`../engine/waits.md`, 5), is offered to the next holder that covers
  it, found as its asker's escalation would be past that holder
  (`proposals.md`, *Where they wait*): the nearest task above that may
  decide, then the tree's requesting person, then the project's
  escalation role. The core's bound alarm does it
  (`lifecycle-holds.md`, 1), never while the question's escalation link
  stands, its holder having asked above about it (`deferrals.md`, 6.2).
  It stays one question:
  - *Who may answer:* its first holder, the task or person it was asked
    of, and its current holder, each as its first holder may: a task in
    the answer form, naming its number; a party with `Answer` in their
    inbox, a role's holder as a person. The first answer settles it and
    reaches its asker as its answer; a later one is refused, naming who
    answered.
  - *Where it shows:* at a task, as an entry, as an escalation is,
    relayed and read in order with its messages, taking none of their
    room, and waking it on arrival; at a party, as a question in their
    inbox. Its first holder keeps it as before. A party who has it in
    their inbox through its first holder, a question its first holder's
    person answers (`../people/README.md`, 5), and again as its current
    holder, by name or by a role they hold, has it there once, as the
    first holder's entry, in every count, page and arrival of their
    needs, since it is one question with one answer; the offer's link
    still answers it for them. Every other holder of that role has the
    offer. Should the first holder's entry go while the question waits,
    the offer shows in its place.
  - *Onward:* at its current holder it has that holder's bound again,
    `waits.question` at a task and `waits.party` at a party, from its
    arrival there, and passes on; at the project's last holder it is
    overdue (`proposals.md`, *Overdue at the last holder*), with no timer
    after. Its asker's wait follows it: one wait, at its current holder.
  - *Kept:* its asker's credit keeps its current holder and since when,
    an optional member that the previous build's records lack, read as
    none, so a restart finds the same, and its asker hears nothing of a
    move but the answer.
- **Words that direct it stay until a run records them.** A task
  **keeps words** when it is an agent task whose runs start from a
  brief, never resuming (../engine/executors-transcripts.md, 1), that is no
  conversation, does not stand (`standing.md`) and is not ended by its
  requester (`lifecycle-endings.md`, 2): a task that resumes holds what it read
  in its window, and a conversation or a standing task is read by its
  person turn by turn. In a task that keeps words, a words message (`messages.md`, 1)
  from a person, or from its requester where that is a task, is
  **kept** when a turn's fence takes it: the fence takes it from the
  inbox as it takes every message, and the task keeps it, whole, among
  its **unrecorded words**, oldest first, until a run of the task
  records it. Words from any other task, a delegate's or one it was
  introduced to, are news, taken as every message is.
  - *Recorded by the run's act.* A run records a message where the
    next run will find it, in a spec it writes or in a note, and says
    so: by naming it in `mark_read`, the act that says it was read, or
    in the `records` of a `note`, which records it once the note is
    written (../engine/executors-tools.md, 1). What records it is that act,
    never the core's reading of a spec or a note. Only a run of the
    task records its words; a number naming none of them records
    nothing and is answered so.
  - *Within the inbox's bound.* Unrecorded words count in the inbox's
    bound, its messages and its bytes, as words waiting in it do, so
    that words or a question past it are refused at the sender's
    entrance as the inbox full; the room kept (above) is unchanged.
  - *In front of every run.* Every run that starts from a brief shows
    them, whole, in its waiting section (../engine/briefs.md, 1.3);
    `words` is among its reasons while one is kept (`messages.md`, 6); one left
    unrecorded is reminded (*Kept, they are held*, below); and the
    task's document lists them
    (`../../client/domain/contract/documents.md`, section 1). They end
    with the task.
  - *Kept, they are held:* each kept message, these words, a kept answer
    and a kept failed result (below), is a holding of jig's
    (`holdings.md`, 2), its subject `message M`, M the number `mark_read`
    takes. Delivered, it is unheard, in the inbox under the rules above;
    the fence that keeps it hears it, with that attempt and the fence's
    wall instant as its receipt; kept, it is owed until recorded or
    deferred, reminded at the park after it was heard, always, then
    every 30 minutes (`holdings.md`, 6), no try spent:
    `You heard message M and left it: record it with mark_read or a note's records, or defer it naming what you wait for.`
    Deferred with `message`'s defer form naming `message M`
    (`deferrals.md`, 3), it reminds nothing until met, its met entry
    `Your deferral of message M is met: CAUSE. You deferred it because WHY. Record it, or defer it again.`,
    or dead, when it is owed and due its reminder at once. Its recording
    settles it (`holdings.md`, 5). Its holding is kept on it as an added
    `droppable` member, none by default; one an earlier build kept is
    read as heard at the first restore, its pace mark that instant.
  - *Why:* a run that read a person's words adding work, then parked or
    was stopped without carrying them into a spec or a note, left them
    nowhere a later run reads (dev.fabrig.ai, 2026-11-18: two of four
    asks dropped by one goal; two messages lost by another whose hung
    run was stopped).
- **Answers to its own questions stay until a run records them.** In a
  task that keeps words, an answer (`messages.md`, 1) to a question the task asked is
  kept when a turn's fence takes it, as directing words are: whole,
  beside its unrecorded words and in one order with them, oldest first,
  until a run of the task records it, by naming it in `mark_read` or in
  a note's `records`, as words are recorded. The answer settled its
  question when it was delivered (`lifecycle-endings.md`, 1); keeping it
  settles nothing more. Every other kind that tells of a question, a
  passed-up question's answer or a question's end among them, is taken
  as before.
  - *Within the inbox's bound,* counted as unrecorded words are: the
    slot and the bytes it took when it was admitted, in the room its
    open question kept, stay counted until it is recorded. So a kept
    answer is never refused and needs no room of its own, and words or
    a question past the bound are refused at their sender's entrance.
  - *In front of every run:* every run that starts from a brief shows it
    whole, naming the question it answers (../engine/briefs.md, 1.3),
    and one left unrecorded is reminded, as words are. It gives its runs no reason:
    `answer` is always offered and chooses no part (`messages.md`, 6), so a run it
    wakes reads what its other reasons choose, and `words` stays the
    reason of words alone. The task's document lists its words alone
    (`../../client/domain/contract/documents.md`, section 1). Kept
    answers end with the task.
  - *Elsewhere, as before:* a task that keeps no words, a conversation,
    a standing task, one ended by its requester or one whose runs
    resume, takes an answer at its fence as every message is taken: its
    person, its session or its window holds it.
  - *Across builds:* kept answers are stored in a member of their own,
    droppable (`../../protocol/store/records.md`, 1), so a store an
    earlier build wrote reads with none, and a build without the member
    drops them and keeps today's rule. Stored among the unrecorded
    words, they would read as words to a build without this rule.
  - *Why:* a run that read the answer to its question and then wrote
    its note as still waiting left the answer nowhere a later run reads
    (dev.fabrig.ai, 2026-11-29: a goal read its answer at turn 41 of a
    long run and noted it pending; every later run trusted the note, and
    the goal waited three hours on an answered question, its closer held
    on the note's `Left:` line).
- **A delegate's failed result stays until a run records it**
  (`temper/docs/design/draft/hint-backstop.md`, 10). In a task that keeps
  words, a result (`messages.md`, 1) saying a delegate failed is kept when a turn's
  fence takes it, as an answer is: whole, beside the unrecorded words and
  answers in one order with them, oldest first, counted in the inbox's
  bound by the slot and bytes it took in the room its delegate kept,
  shown in every brief's waiting section naming its delegate
  (../engine/briefs.md, 1.3), and held as they are, until a run records
  it by `mark_read` or a note's `records`. It gives its runs no reason
  beyond its kind's, and the task's document lists words alone. A done
  or cancelled result is taken at its fence as before. Kept results are
  stored in a `droppable` member of their own, as kept answers are, so a
  store an earlier build wrote reads with none. Why: a run that read why
  its delegate failed and parked without carrying it into a spec or a
  note left it nowhere a later run reads.
- **Within what a run reads.** Every message an inbox admits fits a
  run's message bound as it is rendered (smith's `protocol/limits-derivation.md`,
  1.9), so no run refuses one as too large: words and questions larger
  are refused at their sender's entrance as too large, never cut (a
  party's by the people child, whose bound is at most the run's;
  ../people/acts.md, 1), and every other kind fits by its own bound.
  Configuration checks both against the deployment's message bound
  (`../../protocol/limits.md`), and the fleet admits no
  host whose agent takes less (../engine/fleet.md).
- **Carried whole and read oldest first,** within the run's inbox. A
  run's start carries the messages waiting in its task's inbox that the
  run is offered (`messages.md`, 6), each whole, oldest first, as many as the run's
  inbox takes (smith's `protocol/limits.md`, 2.3); a person's words are
  never cut. With `tasks.run_inbox` offers still unread, the next word
  the run is offered waits in the task's inbox, in order, until a turn
  commits a read that frees room for relay or the run ends, leaving it
  for a later run (../engine/executors.md, 1 and 4).
- **Entries are read as messages are.** A proposal or an escalation
  waiting for a task shows in its inbox as an entry (`proposals.md`), relayed
  and read in order with its messages, and taking none of their room; so
  do a question passed up to it until a fence takes it, a holding's
  met deferral and reminder (`deferrals.md`, 2 and 5), and a connector
  holding's offer (`holdings.md`, 3).
  An escalation's exact offered number is recorded as read only with the
  turn that reaches it, excluding refusals. The bounded set lasts for that
  attempt; a claim or restart offers unresolved entries afresh.
  One decided while offered to a live run keeps its place in that run's
  inbox until a turn's fence reaches it, so the core never relays more
  unread than the run's inbox takes (../engine/executors.md, 4).
- **Refused or unread, a message stays.** A message the run refused (too
  large, its inbox full, a name in use, or the run ending), or left
  unread (after the answer's fence, the last message it read), stays in
  the inbox, untaken, and wakes the task again when the run ends, as it
  would had it arrived then (`messages.md`, 3), but for a delivery of a question whose
  holding is heard or deferred, which wakes nothing by itself
  (`deferrals.md`, 4).
- **Not offered, a message stays too.** A message the run isn't offered
  (`messages.md`, 6) is neither carried at its start nor relayed to it; it keeps its
  place in the inbox, untaken, and is judged again when the run ends, as a
  message refused or left unread is (`messages.md`, 3). A turn takes only the messages
  offered to its attempt up to its fence, so a fence that passes one kept
  back takes nothing of it, nor of one a pace holds (`messages.md`, 3).
