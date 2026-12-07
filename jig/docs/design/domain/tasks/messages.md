# Messages

## 1. What a task hears

| Message | From | Woken by default |
|---|---|---|
| a result: done, failed or cancelled | a delegate | the last of its delegates; any failure |
| a question, expecting an answer | a delegate; passed up to it (5) | yes |
| an answer | its requester | yes |
| a decision on its own proposal | the holder that decided | yes |
| an amendment; a cancel's grace, asking it to finish (`changes.md`) | its requester, a task above it, or a party | yes |
| a cancel | the same; the deployment, closing a conversation (../people/acts.md, 3) | always |
| words | a party; a task holding a reference to it; passed up to it (5) | a party's, yes; a task's, by policy |
| news: a connector's event, classified | its subscriptions (4) | by policy |
| a notice: a task it watches done or held, or no longer read by its tree's requester (4); a proposal passing through; a hold it waits for | its subscriptions; the core | by policy |
| a notice: nothing left to await (`lifecycle.md`, 2) | the core | yes |
| a notice: its last pending dependency done or removed (`lifecycle-endings.md`, 1) | the core | yes |
| a timer | itself | yes |

Proposals and escalations waiting for its decision are not messages: they
are entries of its own (`proposals.md`), which wake it as they arrive, and
again when a run leaves one undecided only as 6 says.

**Hints, and the read that recovers each**
(`temper/docs/design/draft/hint-backstop.md`, 10). News, notices,
amendments and timers are hints, merged as 2 says, the newest standing:
what one merged away would have told is read afresh, never kept. News,
by the read its connector names for its topic (temper's
`temper/docs/design/domain/forge/topics.md`, 1.1); a watched task done
or held, or a proposal passing through, by `read_task` of that task; an
amendment, by `read_task` of the task's own specification, at the
revision the amendment made; a timer, by the time, as it carries
nothing else. What must not be lost is a holding (`holdings.md`, 2) or
kept room (2) instead.

## 2. The inbox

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
    up (5): a party is told the inbox is full, an agent's tool call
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
  every run's reasons (6). What a run that leaves it open brings on is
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
  person turn by turn. In a task that keeps words, a words message (1)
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
    `words` is among its reasons while one is kept (6); one left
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
  task that keeps words, an answer (1) to a question the task asked is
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
    `answer` is always offered and chooses no part (6), so a run it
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
  words, a result (1) saying a delegate failed is kept when a turn's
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
  run is offered (6), each whole, oldest first, as many as the run's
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
  would had it arrived then (3), but for a delivery of a question whose
  holding is heard or deferred, which wakes nothing by itself
  (`deferrals.md`, 4).
- **Not offered, a message stays too.** A message the run isn't offered
  (6) is neither carried at its start nor relayed to it; it keeps its
  place in the inbox, untaken, and is judged again when the run ends, as a
  message refused or left unread is (3). A turn takes only the messages
  offered to its attempt up to its fence, so a fence that passes one kept
  back takes nothing of it, nor of one a pace holds (3).

## 3. Wake policies

A wake policy is data, from a closed vocabulary:

- **for each kind of message** (1): whether it wakes the task, or waits
  for the next activation;
- **for news,** the class the connector gives each event for the task:
  *wakes*, *kept* (news, but nothing the task must act on now), or
  *dropped* (not the task's concern after all, and not kept). The task's
  policy may lower a class, never raise it;
- **markers:** names a connector offers on its
  news (a forge's commit trailers), numbered by the application across
  its connectors, at most 32, so that a policy holds them as one set
  of bits (`markers: u32`, the policy staying a copied value); the
  core passes the set to each connector with each subscription of the
  task's, a goal's among them, and again on an amendment of the
  policy, and the connector classes an event carrying one of its own
  as waking for the task; the class is still the connector's to give,
  and a connector ignores the bits that are not its own;
- **batching,** for kinds that allow it: wake once N have arrived, or
  the oldest is older than T, so a watch hearing a storm of alerts wakes
  once. A person's words, a cancel and an amendment are never batched,
  and never wait behind what a batch holds;
- **a pace,** for the kinds batching allows: wake at most once in a
  span. Such a message wakes the task at once when its last run
  started at least the span before, or it has never run; otherwise it
  waits until the span since that start has passed, and what arrived
  meanwhile wakes it once. A run started for any other message carries
  what the pace holds, as every run carries its inbox (2); a message
  the pace holds is not relayed to a live run, nor taken by a turn's
  fence that passes it, and is judged again when the run ends. A pace is
  not a delay: the first message after a quiet span wakes at once;
- **timers:** wake at a time, or every period.

A holding's entry, a connector holding's offer, a met deferral or a
reminder, makes its task due when it arrives, whatever the policy says
of any kind, with no try spent (`deferrals.md`, 4 and 5; `holdings.md`,
3 and 6): no policy keeps a holder from the work it was handed.

A proposal or an escalation waiting for its decision always wakes a
task: no policy may keep a decision from whoever must make it. One a run
left undecided is its holding's (`proposals.md`, 7; 6 below).

**An escalation waiting for a task makes every message wake it.** While
an escalation waits for a task's decision, from its arrival until it is
decided, ends with its hold or waits elsewhere, every message the task's
inbox admits wakes the task at once, whatever its policy says of the
message's kind: a result that would ride along under `last_or_failure`
or `never`, news a pace or a batch holds or its connector keeps, and a
question, an answer, a notice or a timer the policy doesn't wake on.
Each is the change the escalation waits for (6). It is judged so
wherever the policy is read: its kind is among the reasons of the run it
wakes, a live run is relayed each result as one its policy lets wake it,
and a message a run leaves unread or isn't offered is judged so again
when the run ends. A delivery of a question whose holding is heard or
deferred is no such change and wakes nothing by itself, while a fresh,
unrelated message still does (`deferrals.md`, 4). Once no
escalation waits for the task, the policy judges as before, and a message
a batch or a pace holds wakes by its timer. A proposal waiting for its
decision changes no policy (`proposals.md`, Open questions). So a task
that parks leaving an escalation undecided, as a goal parks on its
repair, runs again on the next thing it hears, the repair's result among
them (decided 2026-11-24).

**A forced result always wakes its requester** (`../model.md`, 12). A
delegate's result is *forced* where the delegate ends marked `wake` by
its requester (below), or is a person task, whose result is an answer:
a coordinator under `last_or_failure` hears its person's answer while
its changes still run. The tasks child decides it in the decision that
ends the delegate and keeps it with the result, as the delegate leaves
its requester's live list, so a restore keeps it. A forced result
wakes its requester at once, whatever its policy says of results,
`never` and `last_or_failure` included, a last success of a task its
closer ends among them; a live run is relayed it as one its policy lets
wake it (6), through the ordinary offer fence, and its kind is among
the reasons of the run it wakes. Until a fence takes it, it is
awaited: its task is due for it, and no closer is made and no
*nothing left to await* is judged while it waits (`lifecycle.md`, 2;
`lifecycle-endings.md`, 3), across a restore too. Delegates that their
requester's own finish cancels end silent, as before, marked or not,
and force nothing. A procedure is woken by every result already, and a
party by none; the rule is an agent task's.

**The `wake` mark** is a delegate's, its requester's choice of whose
result wakes it, made as freely as it schedules that work (the user,
2026-12-06), and names nothing but that delegate, so it adds nothing to
wait for beyond it:

- *Set or cleared* when the delegate is made, by its batch entry
  (`README.md`, section 4), and on a live delegate by its requester's
  amendment of the mark, at any time (`changes.md`, 1).
- *Read at the delegate's end:* marked, its result is forced (above).
- *Rejudged by an amendment:* marking a delegate already ended, whose
  result waits in its requester's inbox and no fence has taken, forces
  that result in that decision, judged then as if it arrived; clearing
  the mark of a live delegate leaves its result to the policy.
- *Followed by the stuck walk* as a delegate the policy selects is
  (`stuck.md`, 2).

A message a run refused, left unread or wasn't offered (2 and 6) is
judged again when the run ends, as if it arrived then: it wakes the task
if its kind does, and otherwise waits for the next activation.

**A question its run heard waits for what the run named.** A park that
leaves its task due again at once, on a message, a proposal or an
escalation it left in place, claims again as soon as it can: a message
never delivered retries at once. What would wake a parked task again and
again with nothing new is a question its runs have heard and can't
answer yet, and that one waits instead: deferred until what its run
named, or reminded at the park where the task is stuck and then at the
30-minute pace until its bound (`deferrals.md`, 4; `stuck.md`, 5;
`holdings.md`, 6). No pause slows a park that wakes at once (the user,
2026-11-30).

Each charter brings a default policy, named with the charter in
configuration (`../../protocol/configuration-engine.md`, section 1) and kept with
it in the settings: an agent task made under the charter, by a batch
entry that names no policy or from a template, which names none
(`../../protocol/configuration-templates.md`, 1), takes the charter's default as
the settings hold it when the task is made, and keeps it as its own;
its creator narrows or widens it by naming a whole policy in the entry,
and an amendment changes it as any policy. A chat's default wakes on
its person's words and on its delegates' results; a coordinator's on
questions, escalations, failures and its last delegate's result
(`last_or_failure`; for a task its closer ends, a failure alone: `lifecycle-endings.md`, 3),
words from its delegates and its person's words, at once, and on news
its connectors class as waking at a pace, at most once in a span (the
reference's coordinator: 30 minutes); most other agents' on
nothing, since they finish within one run. A procedure's policy is its
owner's: it steps on whatever it reads.

A pace's span is nonzero. An invalid wake policy in a batch or an amendment
is refused as `Spec`; an invalid amendment changes nothing of the task
(decided 2026-11-02).

## 4. Subscriptions

A subscription is a task's standing interest in what changes:

- **a connector's topic,** such as a service's alerts or the landings on
  a branch: kept by the connector, which names the task by its number and
  classifies each event for it (../connectors-facts.md, 1.3);
- **another task's state:** done, held, or its result; for a task it
  references, or any live task of its project that its tree's
  requester reads (5, *Waits by reading*);
- **a timer.**

Subscriptions end with the task. A goal's subscriptions to the topics its
connectors offer for goals are the core's to keep, not its executor's
(../model.md, 6.2).

- **Made by mechanics, never by an agent** (`../model.md`, 12). A
  procedure's step, the application's root for a topic it owes a task,
  the core for a goal's topics and a deferral's condition (`deferrals.md`,
  3) make them; no charter declares an agent the subscribe family
  (`../engine/executors-tools.md`, 1). A run an earlier build declared it
  to, adopted across a restart, still calls it until it ends, and a
  subscription a run made before stays until it ends or the task does.

- **One room, every kind alike.** A task holds at most `subscriptions`
  and one more (`README.md`, section 6): to tasks, topics and timers,
  counted alike and in any order, whoever asks, its run, its procedure,
  or the application for news it owes the task, such as a work item's
  topic for the task that holds it. So with the stock `subscriptions`
  of 4, a task watching four person tasks and holding a work item's
  topic fits, whichever came first. One past the room is refused
  `Busy`, naming the room; any other refusal is as before (its task
  closing or ended, its number taken, no room in its inbox for its
  news, 2). An application's topic is asked as any other
  (`SubscribeTopic`), and a route the room refuses keeps what it owes
  unheard, saying so, as one the inbox refuses does (decided
  2026-11-24).
- **A restored task keeps what it holds.** A task's record, its restore
  and the store's row hold as many as the store's schema does, not the
  configured room: a task restored holding more than its room, as after
  `subscriptions` was lowered, keeps every one, and each new one is
  refused until it holds fewer than its room. Its timers are armed as
  any are. A start whose restored timers pass the timers' table, its room
  for every live task, is refused, naming the table, as a restore past a
  table's room is (`README.md`, section 6). A client's view of them keeps
  its own bound (`../../client/domain/pages.md`).
- **A watch by reading ends with the reading.** When a party no longer
  holds a role in a project (../people/acts.md), the core tells the
  tasks child, which ends, in each tree whose root that party requested
  there, every task watch whose target its subscriber does not
  reference (5, *By reference*): the subscription goes, and the
  subscriber hears its last notice, state `unreadable`, in that
  subscription's merged slot (2), judged as that subscription's
  notices are (3). A watch by reference stays. A dependency made by
  reading stays a prerequisite, bounded by its task's deadline: ending
  it would release its dependent early. A project's deletion ends its
  tasks, and needs nothing more. The state is stored as the others are,
  in the tasks family's schema, an added variant moving no version
  (`../../protocol/store/layouts.md`), and carried to clients, in the
  client wire's next version.

*Why one room:* a topic admitted one past the bound fitted in one order
and not the other: a holder that took the topic first had its own
subscriptions stop one short. Its one more is now every kind's, so no
task holds fewer than it could, and no figure moves. The price is that
a task that fills the room with its own subscriptions is refused an
application's topic as any other, its route saying so.

## 5. Who may message whom, and who reads it

- **Along delegation:** a requester and its delegates, both ways.
- **By reference:** a task may message any task it holds a reference to:
  its requester, its delegates, and one it was introduced to. A task
  introduces two tasks it references by giving each a reference to the
  other, within their limits. References are kept with the task, and end
  with it.
- **Waits by reading.** A task may also depend on, or watch, any task of
  its project that the party who requested its tree reads: one holding
  a role in the project reads all of it (../people/public-reading.md, 4).
  The core judges it, since roles are the people child's: with each
  task-made batch, amendment and watch, it tells the tasks child whether
  the creator's tree's root has a person requester holding a role in the
  creator's project, and the tasks child admits by that, at the edge's
  admission; a tree a deployment requested reads nothing by it.
  The same reading admits `read_task` (../engine/executors-tools.md, 1).
  A dependency so made passes the circle check as any other (`holds.md`,
  7). Reading gives no reference: such a task is not messaged, amended or
  introduced by it. A batch's dependency by reading names a live task
  (`README.md`, section 4); an amendment's may name an ended one, on its
  stored row (`changes.md`, *An ended one*); a watch names a live one. A
  later loss of the reading ends the watch (4); a person's batch and a
  maker's keep the reach they have (../people/acts.md, 1).
- **Parties** message the tasks their role lets them see (../people/acts.md
  ).
- **A conversation ended by its result** (`../hosts/charters.md`, 4)
  hears a party's words from its requester alone: any other party's
  words to it, standalone or in a compound operation, are refused at
  admission, the refusal naming the requester (`../people/acts.md`, 1),
  and nothing reaches the task. Where its requester is a task or the
  deployment, no party is its requester: every party's words are
  refused as not offered, which names nothing, a person ancestor's
  too. A task that may message it by reference
  still may, as any task's.
- **No broadcast.** Who may talk to whom stays visible and bounded.
- **A conversation's questions:** a question asked of a conversation
  under a charter the application lists in `answering_charters`, or
  passed or offered to it, is the conversation's alone: it wakes it,
  and is no entry of its person's. The conversation answers it itself,
  in the answer form, or through its application, or asks its own
  person in its own words: by a card, a person task addressed to its
  requester that its application's act makes and links to the
  question, whose answer reaches the conversation as that delegate's
  result (`../people/cards.md`). An unlisted conversation's question
  waits in its person's inbox (`../people/README.md`, 5).
- **Who reads, by its executor.** Whether a task can ever read words or
  a question sent to it is its executor's to say, never its way's, its
  template's or its name's. The other kinds it hears (1) answer its own
  acts, change it, or are news it subscribed to, and stay its own.
  - *An agent task* reads every kind a run of it can be offered (6): a
    question, which is in front of every run (2), and words, unless
    each of its runs is offered only its charter's parts and no part
    names `words`.
  - *A procedure* reads what its connector declares it takes, per
    procedure (`../connectors-procedures.md`, 1.1): words, questions,
    both or neither. One its connector declares nothing of takes both,
    as every procedure's step is handed its task's inbox. The core
    declares its own two, the recurring procedure and the gathering,
    which no step reads (`README.md`, section 5), to take neither.
  - *A job* reads neither: it asks nothing (`../model.md`, 3.2).
  - *A person task* reads both, through its person's inbox: what it
    holds is an entry of its taker's inbox while one holds it, else of
    its addressee's, a person's or each holder's of a role
    (`../people/README.md`, sections 5 and 7).
- **A message for a task that can never read it passes up** its
  requester chain, in the decision that admits it, at its sender's
  entrance. Words or a question a task sends to one that reads none of
  its kind goes to its **reader**: the first task above the one it was
  addressed to that reads that kind, or, past the chain's last task,
  the person who requested that task, who reads both through their
  inbox. The tasks it passes hear nothing of it. It is admitted at its
  reader as any arrival of its kind would be (*Room*, below), and:
  - *it keeps its sender and its words,* marked passed, naming the task
    it was addressed to;
  - *at a task,* it waits in that task's inbox, and is read and wakes
    it as any message of its kind from a task it holds no reference to
    would; its runs see the mark. A question there is asked of that
    task, which answers it in the answer form, its answer reaching the
    asker as from the task it asked;
  - *at a person,* it is held at the chain's last task, the one they
    requested, and is an entry of their inbox (`../people/README.md`,
    section 5): a question as one asked of them, answered there, its
    answer reaching the asker as from the task it asked; words as words
    for them, until they mark them read (`../people/acts.md`, 1). Words
    held for a person are theirs: they wake nothing, no run or step of
    the task holding them is offered them, and no fence takes them;
  - *its sender hears where it went:* a run's call is answered with its
    reader, a task's number or a person's, and the task it was
    addressed to; a procedure's step is told so with what the step made
    (`../connectors-procedures.md`, 1.3). A message its addressee reads
    is answered as before.
- **Nothing above reads it: refused.** Where the chain reaches the
  deployment, a task with no requester above it, or the message's
  sender itself, it has no reader: it is refused at its sender's
  entrance, `Unread`, naming the task it was addressed to and saying
  that nothing above that task reads its kind, and nothing of it is
  committed. A procedure's step is refused whole, as for any message it
  fails.
- **Room.** Its reader admits it within its own bounds, as any arrival
  of its kind (2): words past the inbox's messages or bytes, and a
  question past its unanswered questions or with no room in its asker's
  inbox for the answer, are refused at the sender's entrance as that
  inbox full, naming it, and a reader with a full inbox is not passed
  over. A person's inbox has no room of its own, since what waits for
  them is derived from tasks: what is held for them counts in the inbox
  of the task holding it.
- **Found once.** The reader is found in the admitting decision, from
  the tree as it stands then; an admitted message stays where it was
  admitted, whatever moves after.
- **Already stranded.** Words that a task that reads none held before
  this rule stay in its inbox as they were, and nothing shows them:
  only a message this rule passes carries the mark. Words a person task
  holds are its person's, read through their inbox, from the first build
  that shows them.
- **Kept in the store** with the word: its mark, an added `droppable`
  member read as none, naming the task it was addressed to and whether
  it is held for its holding task's requesting person
  (`../../protocol/store/records.md`, 1). A build before it drops the
  mark: a passed word then reads as its sender's to the task holding
  it.
- **A party's words are not passed.** A party's `Message` reaches only
  a task its act offers, an agent's; to any other it is refused at
  admission as not offered (`../people/acts.md`, 1), and nothing of it
  waits anywhere. The party chose the task from what they see, so the
  refusal tells them at once.
- **The chain entries walk.** Proposals and escalations pass up the
  same chain, to the nearest task above that decides them, then the
  requesting person, then the project's role (`proposals.md`, 3). They
  stop elsewhere, since deciding is not reading: a conversation and a
  kept task read but decide nothing, and a task whose authority doesn't
  cover a decision still reads. Nor do they end with nobody: a decision
  is someone's to make, so it waits for the project's role, while words
  and a question ask no decision, and their sender, told that nothing
  reads them, may act otherwise.
- **Why:** on 2026-11-29 a goal on dev.fabrig.ai sent its requester, a
  milestone, words saying that its landing waited on an answer. They
  were admitted to the milestone's inbox, which nothing reads, and the
  goal was told they were sent. Only a question to a gathering had a
  way out, by a rule of its own; the user asked for one rule, knowing
  no way, template or kind (2026-11-30).

## 6. Why a run runs, and what it is offered

An agent task's charter may hold parts, each with instructions for some of
the reasons a run runs (`README.md`, section 3), so that a run reads the charter's own
instructions and the parts for why it runs, and is offered the messages
those parts are for.

- **A run's reasons** are `first`, its task's first activation, and the
  kinds of message that woke it, each named as jig's store names it
  (`../../protocol/store/records.md`). `first` lasts until a run of the task
  parks idle or finishes: a run parked kept, by its own question, a question
  it owes or a dependency (`lifecycle-endings.md`, 1), leaves the run that continues it `first`
  too, and so does a failed attempt for its retry (`lifecycle-holds.md`, 1). A first run's
  reasons are `first` plus the kinds that woke it, such as a person's words
  waiting at its start.
- **The kinds that woke it:** each kind of a message waiting in its inbox,
  or of an entry waiting for its decision (`proposals.md`), that its wake policy
  lets wake it when it is activated (3). A kind that rides along without
  waking it is no reason: a non-last result under `last_or_failure`, not
  forced (3), or
  news a pace holds, gives none, unless an escalation waits for the task,
  when every message wakes it (3).
- **An open question is a reason.** While a question the task holds
  (`deferrals.md`, 2), asked of it or passed up to it, is open (2) and
  not deferred, `question` is among the reasons of each of its runs,
  whatever woke it and whatever its policy, as an entry waiting for its
  decision gives its kind. So under a charter in parts, a run woken by
  words, a result or news reads the part for questions too, and is
  offered what that part names. A deferred question is no reason until
  its deferral's entry is (`deferrals.md`, 5).
- **Unrecorded words are a reason.** While the task keeps a words
  message unrecorded (2), `words` is among the reasons of each of its
  runs, whatever woke it and whatever its policy, so under a charter in
  parts a run reads the part for words and is offered what it names.
- **A continuation and a retry** run for the reasons of the attempt before
  them, kept with the task (`README.md`, section 3), plus the kinds that wake them at
  their own activation. A retry is due by its backoff, not by a message, and
  its start carries what is waiting then, not what the failed attempt read.
- **The kinds that choose parts:** `question`, `question_answered`,
  `question_ended`, `question_owed`, `escalation`, `proposal`,
  `person_stalled`, `result`, `notice`, `nothing_awaited`, `news`, `timer`,
  `words` and `cadence`, a standing task's turn (`cadence.md`, section 3).
  The others choose none and are **always offered**, each a
  reply to the task's own act or a change to what its run does: `answer`,
  `proposal_decision`, `settings_decision`, `effect_not_made`, `met`,
  `amendment` and `finish_requested`. A person's `words`, which no batch
  holds (3), the entries waiting for the task's decision, which are
  relayed to a live run whatever its parts (`proposals.md`), and a
  holding's met deferral and reminder, whose kind is `question`
  (`deferrals.md`, 5), are always offered too, though their kinds choose
  parts.
- **A part** is for the reasons in its `on`, a nonempty set of `first` and
  the kinds that choose parts, and has instructions of its own. A run reads
  its charter's instructions, then each part whose `on` meets its reasons,
  in the charter's order, each part once (../engine/executors.md, 1); a run no part is
  for reads the charter's instructions alone. A charter holds at most
  `tasks.charter_parts` parts (`../../protocol/limits.md`).
  One whose runs resume may hold parts, which a standing task reads at
  each session's start and keeps through the session (`standing.md`,
  5.4); any other task under it reads its charter's instructions alone,
  every run, and is offered every message: a resumed run keeps the
  instructions its conversation began with, which changing would lose its
  cache and leave its earlier turns read under other words.
- **What a run is offered:** under a charter with parts, the always-offered
  and every kind named in the `on` of a part it reads, for a standing task
  the parts its session's reasons chose (`standing.md`, 5.4); under a
  charter with none, for a task that does not stand under a charter whose
  runs resume, or for a task with instructions of its own (`changes.md`), every
  message, as a charter with no parts gave every run before. The parts are
  those its preparation chose (../engine/executors.md, 1, step 2).
- **A live run hears its results.** Beside what its parts offer, a
  claimed or running run is relayed each delegate's result its task's wake
  policy lets wake it (3), judged as it arrives and again as the run
  takes what waits: under `each`, every result; under `last_or_failure`, a
  failure or a cancel, and the result that leaves the task no live
  delegate, for a task its closer ends too, since a live run is no idle
  task and makes no closer (`lifecycle-endings.md`, 3); and under any
  policy, every forced result, and every result while an escalation
  waits for the task (3). Such a
  result chooses no part of the live run, which keeps the instructions it
  started with; one the run leaves unread is judged again when the run
  ends (3), where, for a task its closer ends, a last success wakes
  nothing (`lifecycle-endings.md`, 3) unless an escalation waits for it.
- **Every reason waiting at its claim.** A message or an entry that
  arrives between a run's preparation and its claim, and whose kind would
  join its reasons (one its wake policy lets wake it, of a kind that
  chooses parts, that its prepared reasons don't hold), prepares the run
  again, so that the run starts with every reason waiting for it, a due
  result among them, and every part those reasons choose. One whose kind
  would add no reason is offered or kept by the parts prepared. Each such
  preparation adds a kind to the reasons, so a run prepares again at most
  once per kind.
- **What isn't offered keeps its place** (2): it is neither carried at the
  run's start nor relayed to it, no fence takes it, and when the run ends it
  is judged again as if it arrived then (3), when it may wake the next run,
  which then runs for its kind.
- **An entry left undecided is its holding's** (`proposals.md`, 7). When
  a run ends with a proposal or an escalation still waiting for its
  task's decision, whether a fence heard it decides, not the parts the
  run was offered:
  - *unheard,* no fence of the run took it, refused or past the run's
    page among them: it wakes the task again for its kind, as an unread
    message would, and its next run reads the part for it;
  - *heard:* it is owed, reminded at that park and every 30 minutes
    after (`holdings.md`, 6), and offered to the task's next run,
    whatever wakes it, its kind among that run's reasons (3). It wakes
    the task when it changes too: a new hold of its held task or a new
    holder makes a new entry, which wakes as an entry's arrival does;
    for an escalation, every message the task's inbox admits while it
    waits, whatever its policy says of the kind (3); for a proposal, a
    message about it, by its own kind;
  - *deferred:* it wakes nothing until its deferral is met or dies
    (`deferrals.md`, 4).

  The held task and its entry are unchanged either way, and the entry's
  stall and routing stay in force (`proposals.md`). A restart wakes an
  idle holder for an unheard entry, and arms its reminders from the
  heard ones' pace marks.
- **The set,** as the store keeps it, is bits: bit 0 for `first`, then
  bits 1 to 14 for the kinds that choose parts, in the order above; no
  other bit is set (`../../protocol/store/records.md`).

## 7. Open questions

- **A procedure its connector declares nothing of** takes words and
  questions (5), as every procedure's step was handed its task's inbox,
  and some relay what they hear (temper's change procedure,
  `temper/docs/design/domain/forge/change/questions.md`, 1). One whose
  steps read neither, such as one reading its delegates' results alone,
  keeps what is sent to it until its connector declares so. Whether an
  undeclared procedure should take neither instead is undecided: it
  would pass such messages up with no declaration, and change every
  procedure that reads them until it declares.
