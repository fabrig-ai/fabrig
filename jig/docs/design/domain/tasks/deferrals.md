# Deferrals

Provisional, 2026-11-30, revised 2026-12-01. A holding deferred by its
holder until something named (`holdings.md`, 5): the act, what it
waits for and for how long, what that does to the holder's wakes and
reminders, the entries that bring it back, and how a question's
deferral passes up and is kept; and where a question's holding is kept
and when it is heard. Written from
`temper/docs/design/draft/deferred-questions.md`, 3 to 7 and 11, and
`temper/docs/design/draft/hint-backstop.md`, 4, 5 and 9. A holding, its
receipt and its reminder are `holdings.md`'s. A question's credit, its
answer and its end are `lifecycle-endings.md`, 1; its pass-up at its
bound `messages.md`, 2; the walk that judges a question's reminder at a
park is the stuck check's (`stuck.md`, 5); what those waiting see of a
deferral, on the asker's wait and among the holder's received
questions, is `../engine/waits.md`, 2 and 4.

## 1. In one page

- **A question's holding** (2) is a question at one holder: its first
  holder, or a task it was passed up to (`holdings.md`, 7). Each keeps
  its own heard fact, reminder and deferral.
- **Heard** (2) is exact: a committed fence of the holder's attempt took
  the question's word or entry by its offered number. A question never
  heard keeps the inbox's rules (`messages.md`, 2 and 3).
- **Deferring** (3): `message`'s `defer` form names a question the task
  holds, or any other holding by its subject, and a connector's `defer`
  one of its holdings on the holder's behalf, with what it waits for (the answer to a question the task
  asked, or the end of a task of its own work, never a time) and why. The
  act installs its condition in its own commit, or is refused by name.
- **Deferred, it wakes and reminds nothing** (4). When the condition is
  met, the task is made due with an entry saying so; when it can no
  longer be met, or six hours pass unmet, the deferral ends and the
  holding is owed again (`holdings.md`, 6).
- **Holding entries** (5): a connector holding's offer, the met deferral
  and the reminder reach runs as numbered entries until a fence takes
  them.
- **A question's bound is its backstop** (6). A deferral moves no bound.
  Passed up, the question starts a fresh holding, the old deferral
  shown as context. While its holder's own question or person task
  about it stands, its escalation link holds the bound (6.2).
- **Kept** (7) as droppable members, so an older build keeping a newer
  store goes back to its own rules.

## 2. A question's holding and its heard fact

- **A question's holding** (`holdings.md`, 7) is the question at its
  current holder:
  - *at its first holder,* the task it was asked of, while it has not
    passed on: kept on the question's position at that task
    (`../../protocol/store/README.md`, 10.7);
  - *at a task it was passed up to* (`messages.md`, 2, *A question left
    past its bound passes up*): kept on its asker's offer of it, whose
    relay names the holder's entry number. A fence takes the entry by
    that number; the acts name the question by its own.

  A question has one holding at a time. A party holding it, a person or
  a role, keeps none: a party answers in its inbox and defers nothing.
  Once the question passes on, the holding it left is a **former
  holding**: it wakes, quiets and reminds nothing, and its holder that
  was the first keeps only its right to answer (`messages.md`, 2) and
  its waiting section's line (`../engine/briefs.md`, 1.2). A delivery
  of it still waiting in a former holder's inbox, never heard, keeps the
  inbox's rules there.
- **Heard.** A question is heard in its holding once a committed fence
  of an attempt of its holder takes the question's word, at its first
  holder, or its passed-up entry, at a task it was passed up to, by its
  number among the attempt's exact offers (`messages.md`, 2, *Carried
  whole and read oldest first*). The tasks child records it in that
  fence's own decision, with the attempt and the fence's wall instant
  as its receipt (`holdings.md`, 4). A start list cut short, an offer
  the run refused, and a relay committed but not reached by a fence
  leave it unheard. What a run's parts cover, or the brief's waiting
  section showing it, never makes it heard. Once heard it stays heard
  in that holding, and later runs find it in their waiting section: a
  heard passed-up entry is no longer carried as an entry.
- **Unheard,** a question is judged as every other message: its waiting
  delivery wakes the task when the run ends, as its kind's policy says
  (`messages.md`, 2, *Refused or unread, a message stays*, and 3). This
  document changes nothing for it, but that the deferral (4) quiets it
  too.
- **Restored from an earlier build:** a seen fact with no receipt is
  read as heard (`holdings.md`, 9). A question's position holding no
  holding at all, open at its first holder, whose word that holder's
  inbox no longer holds is read as heard at the restore, since only a
  fence takes a question's word; a passed-up offer holding none is read
  as unheard, its entry carried again as before.

## 3. Deferring a question

- **The act:** `message`'s fourth form (`../engine/executors-tools.md`,
  1):
  `{"target": ASKER, "form": "defer", "question": N, "words": WHY, "until": UNTIL}`.
  `target` is question N's asker; `words` the reason, 1 to 200 bytes of
  UTF-8 on one line, plain words for a person; `until` an object naming
  exactly one of:
  - `{"answer": Q}`: the answer to Q, an open question this task asked;
  - `{"task": T}`: task T's end, T part of this task's work: the task
    itself, one of its live delegates, a live delegate of a live
    gathering that is one of them (`gatherings.md`, 6), or, deferring a
    question, a task that question's asker names among its
    dependencies, its `after`.

  It sends the asker nothing. No `until` names an instant
  (`../model.md`, 12): an `at` is refused (below). A deferral until an
  instant that an earlier build admitted is kept as it was stored, its
  timer armed across restores, and meets or ends by the rules below.
- **Any other holding, by its subject:** the same form with `holding`
  in place of `target` and `question`,
  `{"form": "defer", "holding": SUBJECT, "words": WHY, "until": UNTIL}`,
  SUBJECT a holding's subject as its entries and the brief's *What you
  hold* name it (`holdings.md`, 2), as `finding 2/174`. It names the
  holding of this task with that subject, the one whose generation
  started first where two owners' share it; a question keeps its
  `question` form. A connector's holding so deferred is deferred as its
  owner's `defer` would defer it, and the owner hears `deferred` with
  what it waits for and why (`holdings.md`, 8). Its answer is
  `SUBJECT deferred`.
- **A connector's act:** its `defer` (`holdings.md`, 8), made on its
  holder's behalf by the holder's own call to the connector's tool,
  names one of its holdings by subject and generation, the calling
  attempt, an `until` as below, and its words, 1 to 200 bytes on one
  line. It is answered `deferred` or `defer_refused` in that decision,
  and the connector words its own answer to the call.
- **Admitted** for an open question N whose current holding is this
  task's (2), asked by `target`, whose asker has a `question` or `party`
  wait for it with a bound (`../engine/waits.md`, 4 and 5). The core
  stamps the act with that bound, read where the asker's waits are
  computed. A question with no such wait, as one asked of a task other
  than its asker's requester, has no backstop and is refused. Naming N
  is the run's own act, so it needs no heard fact: a run may read a
  question and defer it in the same turn. An attempt on a host tools'
  contract older than the one declaring the form can't call it
  (`temper/docs/design/protocol/wires.md`, 7). A connector's `defer` is
  admitted for a holding of its own that the task holds at that
  generation, heard or not; it has no bound, so the six hours (below)
  are its backstop and the bound's checks are a question's alone. A
  `holding` defer of a connector's holding is admitted by the same
  checks, at the generation the task keeps, the calling attempt its
  attempt; one of jig's own, a proposal or an escalation waiting for
  the task or a message it keeps (`holdings.md`, 2), by the same checks
  too. A holding other than a question has no asker, so its `task` is
  the holder itself, one of its live delegates, or one of its
  gathering's (`gatherings.md`, 6).
- **Each `until`'s condition,** checked and installed in the act's own
  commit:
  - *answer:* Q must be a live credit of this task's own. Its credit is
    the condition; nothing more is installed. Met when Q's credit is
    settled, by whoever answers it, also after Q passes up; dead when Q
    ends unanswered (`lifecycle-endings.md`, 1).
  - *task:* first, T is part of the holder's work (above), checked
    once, at admission: an amendment that later drops T from the
    asker's `after`, or T's leaving the holder's delegates, leaves the
    deferral to its ordinary end. Then a watch of T's end, a task
    subscription asking for its result alone, numbered by the core as
    `subscribe`'s is and admitted by the watch's own rule: a live
    target, read access by reference, through a gathering
    (`gatherings.md`, 6), or by the tree requester's role,
    room for the subscription and room for its notice (`messages.md`, 4
    and 5). A delegate's result, a
    person task's answer and a change landing are each a task's end.
    Met by its notice of T's end; dead by its notice `unreadable`. T may
    be the holder itself: the holding then stays deferred until the
    holder's end, which ends the holding too, and the watch holds off
    no closer (`lifecycle-endings.md`, 3).
  - *at:* refused, whatever its instant, before any other check of the
    `until`. One an earlier build admitted is a timer subscription,
    once, in the same room, met when it fires.

  A deferral's watch or timer is an ordinary subscription of the
  holder's, counted in its room; the deferral names it as its
  condition, and its notice or timer word meets the deferral instead of
  waking the task by its own kind. A run's `unsubscribe` of it removes
  it and ends the deferral dead. While the deferral is unmet, it is
  never awaited for its holder's closer, whatever it waits for (4).
- **Six hours at most** (the user, 2026-12-01): a deferral until an
  answer or a task's end still unmet six hours after its *since* ends
  dead then (4).
- **No circle of deferrals.** A deferral is refused where it closes a
  circle, checked as a new dependency is (`holds.md`, 7), over these
  edges: from a holding deferred until Q's answer, to Q's current
  holding; from a holding deferred until T's end, to the holding of
  each open question T asked its requester, since T can't end done
  before their answers (`lifecycle-endings.md`, 1). The walk reaches at
  most `tasks.tree_tasks` holdings; one that would reach more admits the
  deferral, its bound behind it. Every edge out of a holding is its
  deferral, made only by this admission, and a pass-up or a move
  starts the holding afresh with none, so no circle closes later.
- **One deferral a holding.** A later `defer` of the same question in
  the same holding replaces the earlier one, and the earlier one's
  condition is disarmed in the same commit: its watch or timer removed,
  so a late notice of it meets nothing. A refused `defer` leaves the
  earlier one as it was.
- **Kept with the holding:** the `until`, the reason, the *since* (the
  act's wall instant), the attempt that made it, its condition's
  identity (the subscription's number, none for an answer), and, once
  met, its entry's number (5).
- **Its answer** is `Question N deferred`. **Its refusals,** each naming
  the check that failed, a `task` until's work check before the watch's
  own; a connector's `defer` is refused by the same checks, but the
  bound's, and the connector words them:

  | Why | Words |
  |---|---|
  | answered | as an answer to it is refused: `question N was answered by …` |
  | not open | `Refused: question N is not open` |
  | not held here | `Refused: question N is not held by this task; only its current holder defers it` |
  | no such holding | `Refused: SUBJECT is no holding of this task's` |
  | no bound | `Refused: question N has no bound to fall back on; answer it, or ask your requester` |
  | words | `Refused: a deferral's words are 1 to 200 bytes on one line` |
  | answer | `Refused: until answer Q: Q is no open question of this task's` |
  | task, not its work | `Refused: until task T: T is not part of this task's work` |
  | task | `Refused: until task T: ` then the watch's own refusal, as `subscribe` answers it |
  | at | `Refused: until at: a deferral waits for an answer or a task's end, never a time` |
  | circle | `Refused: deferring question N so would close a circle of deferrals` |

## 4. What a deferral does

- **No wake of its own, and no reminder.** While its holding is
  deferred, it is not owed, so it is never reminded (`holdings.md`, 6),
  and a question is no reason for a run (`messages.md`, 6). The leftover pass at a run's
  end, the stuck check (`stuck.md`, 4) and an escalation holder's wake
  on every message (`messages.md`, 3) all skip a delivery of a question
  whose holding is heard or deferred. A fresh, unrelated message still
  wakes an escalation holder.
- **Met, it makes the task due.** When the answer settles, the watched
  task ends or the time comes, the tasks child records the deferral met
  in that decision, the core numbering its entry (5), and the task is
  due as soon as it can claim, whatever the wake policy says of the
  message that carried it. A task with a live run is relayed the entry
  as its parts allow, and is due for it at the run's end if no fence
  took it.
- **At equality the bound wins.** A condition met at or after question
  N's bound, before its pass-up is taken, takes the pass-up first in
  that decision (6), so the deferral is context by then and its entry is
  never made.
- **Dead, it ends.** A deferral whose condition can no longer be met (3:
  its question ends unanswered, its watch ends unreadable, or its
  condition is unsubscribed), or that is unmet six hours after its
  *since* (3), ends in the decision that kills it, its watch or timer
  removed. Its holding is then owed again, its pace mark that instant
  (`holdings.md`, 6): a connector holding is due its reminder at once,
  and a question is judged as a heard question left open (`stuck.md`,
  4), in that decision. A holding that ends its deferral unheard is
  heard then, its receipt the deferral's own attempt and *since*,
  since that act named it (`holdings.md`, 4).
- **A run in between** finds the deferred question in its waiting
  section with its deferral (`../engine/briefs.md`, 1.2), and may answer
  it early or defer it again.
- **The stuck walk** needs no edge of its own for it: an `answer`
  until names one of the task's own open questions, and a `task` or
  `at` until one of its subscriptions, each already a wake the walk
  follows (`stuck.md`, 2).
- **Nothing left to await** counts each live question the task holds,
  open at its first holding, passed up to it or deferred, as something
  awaited (`lifecycle.md`, 2), and a `task` until's watch as a watch
  and an `at` until's timer as a timer. For its closer, nothing a
  deferral installs is awaited, its watch of any task's end or its
  timer: what it defers is awaited as itself, a question or a decision
  holding still holding the closer off and a connector's holding not.
  Its condition stays installed while the closer runs, with these end
  rules (`lifecycle-endings.md`, 3).
- **The owed-question reminder** (`lifecycle-endings.md`, 1), about the
  task's own question to its requester, is untouched.

## 5. Holding entries

- **Three kinds:** a connector holding's offer (`holdings.md`, 3), a
  met deferral, and the reminder of a heard holding left owed
  (`holdings.md`, 6). Each is kept on its holding until a fence takes
  it, and reaches runs as an entry read as a passed-up question is
  (`messages.md`, 2, *Entries are read as messages are*): projected,
  taking no inbox room, waking the task on arrival.
- **Numbered by the core** in the decision that makes it, a fresh
  message number, as a nothing-awaited notice's is (`lifecycle.md`, 2).
  Several made in one decision are numbered together and share one
  activation.
- **Always offered, never cut.** Each is offered to every run whatever
  its parts; a question's kind is `question` among the run's reasons, so
  the part for questions is read, and a connector holding's `news`
  (`messages.md`, 6). A run's start carries every pending reminder and
  met entry within its inbox's room before any other message, the rest,
  connector holdings' offers among them, filling what is left, oldest
  first (`holdings.md`, 3); one past the room waits for relay or the
  next run. They are carried in number order with the rest.
- **Taken by a fence** that reaches its number among the attempt's
  exact offers: an offer's taking makes its holding heard (`holdings.md`,
  4); a met entry's ends its deferral and moves the holding's pace mark;
  a reminder's spends the holding's reminder for that hearing and moves
  its mark (`holdings.md`, 6). One left untaken, refused or past a
  fence, wakes the task again when the run ends, as an unread message
  would.
- **From** the question's asker, so its line names who asked; a
  connector holding's from its owner, as that connector's news is.
- **Its words:**
  - met: `Your deferral of question N is met: CAUSE. You deferred it because WHY. Answer it, or defer it again.`,
    CAUSE `the answer to question Q has come`, `task T has ended` or
    `the time you named has come`;
  - reminder: `Question N is still open: answer it, or defer it naming what you wait for.`;
  - a connector holding's met: `Your deferral of SUBJECT is met: CAUSE. You deferred it because WHY. Settle it, or defer it again.`,
    and its offer and reminder as `holdings.md`, 3 and 6 give them.

  N is the question's own number, the one the answer form takes;
  SUBJECT the holding's subject as its owner names it.

## 6. The bound, the pass-up and the end

### 6.1 Unmoved by a deferral

- **Unmoved.** A deferral moves no bound. Its question passes up at its
  bound as `messages.md`, 2 says, `waits.question` at a task and
  `waits.party` at a party, each capped by the asker's deadline
  (`../engine/waits.md`, 5), unless its escalation link holds it (6.2).
- **Passed up, a fresh holding.** The holding it leaves becomes a
  former one (2): its deferral's condition is disarmed, and the
  deferral, its `until`, reason, *since* and attempt, is kept on the new
  offer as **context**, shown to the new holder (`../engine/briefs.md`,
  1.2). The new holding is unheard, with no deferral, its reminder
  unspent and no pace mark; the new holder may defer it in turn. A party holder keeps
  the context for the next task holder, which shows the deferral of the
  last task holding it left, none where that one had none.
- **At the last holder** the question is overdue (`proposals.md`,
  *Overdue at the last holder*). A deferral there still quiets its
  wakes, and no alarm follows.
- **Settled or ended.** The first answer, by its first holder or its
  current one, settles it (`messages.md`, 2) and disarms its holding's
  condition in that decision. A question ending unanswered, or its
  holder ending, ends its holding the same way.
- **Moved.** A move that gives a question a new first holder
  (`changes.md`) starts its holding afresh there, unheard and
  undeferred, disarming the old deferral's condition.

### 6.2 The escalation link: one question climbs at a time

Written from `temper/docs/design/draft/answered-where-asked.md`, 5.1. A
holder that asks above about a question it holds carries the wait up
with its own question; the question below waits for that, never offered
on beside it, so a person is never asked both.

- **The link:** a question's holding (2) keeps `escalated`, what its
  holder asked above about it: `question Q`, a question the holder
  asked, or `task P`, a person task the holder made (a delegate whose
  executor is a party or a role).
- **Set** in the commit of the holder's `defer` (3) whose `until` names
  the answer to Q, always the holder's own question, or the end of P, a
  person task the holder made; by a card's act
  (`../people/cards.md`, 3); and by a procedure's question asked about
  it, the step's `AskAbove` operation, which sends the procedure's
  question to `task` as a `message` in the question form does and, in
  the same commit, sets `question Q` on the holding of `asker`'s
  question `question`, Q the number that question takes. A procedure
  that relays a question it holds asks above so, and its relayed
  question is never offered on beside its own. The link is set only on
  a holding the procedure's task holds as the step commits; for any
  other the question is sent without one. A `defer` until another task's end or an
  instant sets none and leaves a standing link as it is; one that sets
  a link replaces the one before.
- **Held while it stands:** neither of the core's alarms offers the
  question on, the bound's offer at its holder nor the asker's wait
  (`messages.md`, 2; `../engine/waits.md`, 5). The holder's own
  question, or its person task, carries the wait up the chain under its
  own bound. The asker's deadline still caps the asker's wait, as
  today: where the asker has one, the question is offered on at it.
- **Durable, apart from the deferral:** kept on the holding, not on the
  deferral's condition, so it outlives the deferral's six hours (3), a
  reminder and a restart. The six hours' end only makes the holding
  owed again, its reminder waking the holder (4).
- **Cleared** in the decision that ends what it names: Q answered or
  ended, P answered, failed or cancelled. Cleared too when the holding
  ends (6.1): the question settled, ended, moved or offered on, the
  fresh holding starting without it. An alarm reads the link against
  the live records, so one naming what has already ended, a lost watch
  or a restart included, is cleared then.
- **Counted afresh:** where it clears with the question open at the same
  holding, the question's bound counts from the clearing's instant,
  `waits.question` from then, capped by the asker's deadline; the
  holding keeps that instant, `recount`.
- **At the top:** a holder's own question that reaches its last holder
  is overdue there (`proposals.md`, *Overdue at the last holder*), and
  the question below stays linked, so one need stands, at the top.
- **A question with no bound** (3, *no bound*) can't be deferred and has
  no bound to hold. A card's act links it all the same, the link then
  marking it for the card's end and its conversation's close alone
  (`../people/cards.md`, 4 and 5).
- **Generic:** jig knows a holding, what its holder asked above about
  it, and a card; a goal or a standing role linking its builders'
  question to its own question gets the same as a chat's card.

## 7. Kept

- **Optional members, read as none, kept as droppable** (`../../protocol/store/layouts.md`, 5.6):
  the holding on a question's position, and the holding and the context
  on an asker's offer, in the tasks family's schema; each a
  `droppable` option with its default `none`; within a holding, its
  receipt and its pace mark (`holdings.md`, 9). A store of an earlier
  build reads as 2, *Restored from an earlier build*, says, and an
  older build keeping a newer store drops them and goes back to its own
  rules; the watch or timer a dropped deferral named then wakes its
  task once, as a plain notice or timer word. A connector holding keeps
  its deferral in its own row (`holdings.md`, 9).
- **The escalation link** (6.2) is two more such members of a holding,
  `droppable escalated: option AskedAbove = none`, `AskedAbove` an enum
  of `question: u64` and `task: u64`, and `droppable recount: option
  u64 = none`. A holding of an earlier build has no link, and its
  question's bound counts as before.
- **The act's answer and refusals keep the previous layout too:** the
  answer is the `sent` call part with a `droppable` mark `deferred`, its
  message the question's number; a refusal is a `TaskProblem` with a
  `droppable` member naming the deferral's check, beside a `why` the
  previous build reads (`State` for each, `Circle` for a circle, the
  watch's own for a `task` until). The six hours' refusal is a further
  `droppable` member beside the deferral's check, so the previous build
  drops it and renders the bare refusal too, and so are the `at` and
  the work refusals (3), the stored `at` variant of an `until` staying
  as it was: an enum's variant no plan removes
  (`skein/docs/design/data/codec/README.md`, 3). An older build drops them
  and renders `Message N sent` and the bare refusal. A `holding` defer's
  answer and refusals take the same layout, its subject a further
  `droppable` member.
- **The entries' kinds,** `deferral_met`, `question_reminder` and the
  connector holdings' kinds among the stored message kinds, are
  projected and never written as an inbox word or an activity line, so
  no stored value holds them.
- **A restart keeps a deferral** and its condition: a credit and a watch
  survive as they do, and a timer re-arms as every timer does. A time
  that passed while the engine was down is met at the restart, as a
  timer's is, and six hours that passed end their deferral at the
  restart. A pending entry keeps its number.
- **Tested both ways:** the previous layout opened by this build, and a
  store holding a committed deferral, a pending entry and a defer's call
  answer reopened by the previous build's plan.

## 8. Open questions

- A reminder inside the run: `wait` answering that a question is still
  open before it parks, which crosses smith's boundary (the draft, 12).
- What `until` can name beyond an answer, a task and a time.
