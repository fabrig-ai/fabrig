# Holdings

Provisional, 2026-12-01. Work an owner hands a task, kept by jig on
the holder's side: who owns it and what it is, the entry that offers
it, the fence that hears it and the receipt its owner gets, how it is
settled, deferred or owed, and the reminder an owed one gets. Written
from `temper/docs/design/draft/hint-backstop.md`, 3, 4, 5, 7, 9 and 12,
and revised the same day from its 6 for findings, the first connector
owner: a brief lists what its task holds, and its lines offer it.
A holding's deferral is `deferrals.md`'s; a question's credit, answer,
bound and pass-up stay `messages.md`, 2's and `lifecycle-endings.md`,
1's; the stuck walk is `stuck.md`'s.

## 1. In one page

- **A holding** (2) is a piece of work an owner hands a task: an owner,
  a subject of at most 64 bytes, its holder and a generation. Its
  owners are jig's questions, proposals and escalations and kept words,
  and connectors. A connector's holding is started by its owner's
  `hold`, in the decision that assigns the work.
- **Offered by its entry** (3): a numbered entry whose number names one
  payload, never two, carried and relayed as messages are and taking
  no inbox room. A run's start carries a page of them; what is past the
  page is not offered by it.
- **Listed in the brief** (3): every brief lists its task's connector
  holdings in *What you hold* (`../engine/briefs.md`, 1.5), and a line
  naming an unheard one offers it too.
- **Heard, an exact fact** (4): a committed fence of its holder's attempt
  took its current entry by number, from the page or from a line of its
  brief. A connector owner hears so in that
  fence's decision, as a receipt; jig's questions record it directly.
- **Settled, deferred or owed** (5): settled by its owner's act, deferred
  by its holder until something named (`deferrals.md`), owed when heard
  and neither.
- **Reminded** (6): an owed holding gets a reminder entry at the park
  after it was heard, then every 30 minutes while it stays owed,
  coalesced into one wake per holder, no try spent.
- **Questions** (7) are holdings whose owner is jig: the seen fact of
  the previous build is their heard fact, and their bound and pass-up
  stay their own.
- **A connector's side** (8): `hold` and `settle` up, a `holding` ask
  down, each within one decision.
- **Kept** (9) as added members and rows with defaults.

## 2. A holding

- **Who and what.** An owner; a subject the owner names, 1 to 64 bytes
  (`2/174`, a question's number); the holder, an agent task; and a
  generation, which tells this holding from an earlier or later one of
  the same subject. Receipts, deferrals and reminders belong to one
  generation, so whatever names another changes nothing.
- **Its owners:**
  - *jig's questions* (7): the subject is the question's number, the
    holder its current holder, and each holder's holding is a
    generation of its own, told apart by where it is kept
    (`deferrals.md`, 2), so no number is stored;
  - *jig's proposals and escalations* (`proposals.md`, 7): a proposal or
    an escalation waiting for a task, its subject `proposal P of task T`,
    `proposal P of person N` or `escalation of task T`, each task it
    waits at a generation told apart by where it is kept, as a
    question's;
  - *jig's kept words* (`messages.md`, 2, *Kept, they are held*): a
    directing words message, a kept answer or a delegate's kept failed
    result, its subject `message M`, one generation;
  - *a connector*: the subject is its own bytes, the generation its own
    number, which it advances each time the work starts again (filed,
    handed back, reopened), and the holding's **line**, 1 to 256 bytes
    of UTF-8 on one line, plain words for the holder, is its own. jig
    keeps it on the holder's task record, keyed by the connector, the
    subject and the holder.
- **Started by the assignment.** A connector starts a holding with its
  `hold` (8) in the decision that assigns the work, whatever else it
  sends the holder. jig admits it there or refuses it by name:
  - *refused:* a holder that is not a live agent task; a subject or a
    line outside its bounds; a holder already holding
    `tasks.inbox_messages` live connector holdings, as unanswered
    question positions are bounded (`messages.md`, 2). jig keeps
    nothing of a refused `hold`, and its owner hears `refused` in the
    same decision (8);
  - *a later generation* than the one jig keeps for that subject at that
    holder ends the kept one, as if settled (5), and starts the new one,
    unheard, with a fresh entry (3);
  - *the kept generation again* changes nothing: no entry, no wake,
    whatever its line says, so a repeat costs nothing;
  - *an earlier generation* is ignored.
- **Delivered or blocked is the owner's fact,** in its own table, one
  current state a holding, no history: a `hold` jig admitted is
  delivered, since jig then offers it whatever the holder's inbox holds;
  one refused is blocked, and the owner's own backstop retries it (the
  draft, 8). jig keeps neither: a holding it keeps is delivered.
- **Ended** by its owner: a connector's `settle` naming the kept
  generation (5), or a later generation's `hold`; a `settle` naming
  another generation is ignored. **Ended with its holder:** a holder
  that ends ends each connector holding it holds, and each owner hears
  `ended` for each in that decision, to reassign or close the work. A
  question's holding ends as `deferrals.md`, 6 says.
- **Never evicted.** A live holding stays until its owner ends it or its
  holder ends; an owner that must drop one settles it.

## 3. Offered by its entry

- **One current entry a holding.** A connector holding's entry is made
  when its generation starts, a fresh message number numbered by the
  core in that decision, as every holding entry is (`deferrals.md`, 5).
  A question's offer is its word at its first holder and its passed-up
  entry at a task it was passed up to (`deferrals.md`, 2).
- **A number names one payload.** An entry keeps its number and its words
  until a fence of the attempt it was offered to takes it, or that
  attempt ends. A holding that starts again gets a fresh entry with a
  fresh number; the old entry, where a live attempt was offered it,
  keeps its place in that attempt's offer until a fence reaches it or
  the attempt ends, and credits nothing (4). A claim or a restart offers
  the current entry afresh, by the same number.
- **Its words:** `You hold SUBJECT: LINE`, the subject and line as its
  owner gave them. Its kind is a projected message kind of its own,
  `holding`, read as a passed-up question's entry is (`messages.md`, 2,
  *Entries are read as messages are*): taking no inbox room, always
  offered whatever the run's parts, its kind `news` among the run's
  reasons (`messages.md`, 6).
- **The page.** A run's start carries the pending reminder and met
  entries first (`deferrals.md`, 5), then the waiting messages and
  holding entries in number order, oldest first, as many as the run's
  inbox takes (`messages.md`, 2, *Carried whole and read oldest
  first*): that is the page. An entry past it is not offered, so it
  stays unheard by the page; it is relayed as room frees, or carried by
  the next run. A summary, a count, the brief's waiting section, and
  *What you hold*'s count of deferred holdings and its `and N more`
  line offer nothing; its holding lines do (below).
- **Listed in the brief** (the draft, 6). A run that starts from a
  brief lists its task's live connector holdings in the brief's *What
  you hold* (`../engine/briefs.md`, 1.5), oldest first, as many as its
  budget takes. A line naming an unheard holding offers it: the
  attempt's exact offers gain the holding's current entry number, kept
  apart from the page, whose room `tasks.run_inbox` bounds alone, and
  bounded by the holder's live connector holdings (2). A holding the
  page carries and a line names is one offer, heard once. One past the
  section's budget is offered by the page alone. One whose generation
  starts again after its brief was planned is offered by its fresh entry
  alone: the line named the old one, which credits nothing (4). Owed
  and met lines offer nothing new: an owed holding is heard already, and
  a met one's entry is on the page (`deferrals.md`, 5).
- **It wakes its holder** when it arrives, whatever the wake policy says,
  no try spent, as every holding entry does (`deferrals.md`, 5). Several
  made in one decision share one activation.
- **A quiet one wakes nothing as it arrives:** a connector holding whose
  `hold` says `wakes: false` (8) makes no activation of its own. It is
  offered as any is, by the next run's page and its brief's line, so a
  holder that runs for anything else hears it, and its reminder and met
  entries wake as every holding entry does. Why: an owner's events that
  never woke their holder, a chat's lines of its work among them
  (`temper/docs/design/domain/copies/following.md`, 3), keep their
  wake as they are and still can't be lost.

## 4. Heard, and the receipt

- **Heard:** a committed fence of an attempt of the holder takes the
  holding's current entry by its number among the attempt's exact
  offers (`messages.md`, 2); for an entry its brief's *What you hold*
  line named (3), any committed fence of that attempt takes it, the
  brief coming before every read. Only what the offer named counts: an
  entry of an earlier generation credits nothing; a start cut short, an
  offer the run refused, and a relay committed but not reached by a
  fence leave it unheard; what a run's parts cover, a brief's section
  showing it but for *What you hold*'s holding lines, or a count naming
  it, never make it heard. Once heard, a
  holding stays heard in its generation.
- **Kept as its receipt:** the attempt whose fence took it and the
  fence's wall instant.
- **A connector owner hears it in the same decision.** The fence's
  decision sends the owner `holding { holder, subject, generation,
  heard { attempt, at } }` (8), a notification on its topics capability
  (`../connectors.md`, 2, *What crosses, by capability*), and the
  owner's own write joins that decision (`../root.md`, 5, *Hand-offs
  between children*). One receipt a generation: a holding is heard
  once, and no receipt names a generation jig no longer keeps. An owner
  ignores a receipt for a generation it has moved past.
- **jig's questions record it directly** on the question's holding
  (`deferrals.md`, 2), in the fence's decision; no ask leaves jig.
- **Heard is not handled.** A fence proves the offer was in a turn that
  committed, not that the run acted on it: that is what owed and its
  reminders are for (5, 6).

## 5. Settled, deferred, owed

- **Settled** by its owner's own act on the work, in one decision that
  also retires the holding's entries, its offer, reminder and met entry,
  and disarms its deferral's condition (`deferrals.md`, 3): a question
  answered (`messages.md`, 2); a connector holding's `settle`. A fence
  that commits after a settle takes the entry its attempt was offered
  and reopens nothing: no holding comes back and no receipt is sent. A
  settle after the receipt still ends the holding.
- **Deferred** by its holder, until an answer it asked for, a task's
  end, or a time at most six hours ahead (`deferrals.md`, 3 and 4).
- **Owed:** heard, neither settled nor deferred.
- **So each holding is one of:** unheard, owed, deferred until what, or
  settled and gone; whether its signal was delivered or blocked is its
  owner's (2).

## 6. Reminded

- **The pace is 30 minutes,** the same for every holder (the user,
  2026-12-01).
- **At the park after it was heard.** When a run of its holder parks,
  each owed holding the holder heard, with no reminder pending and its
  reminder for that hearing unspent, gets one reminder entry: always,
  for a connector holding, a proposal or escalation and a kept message;
  for a question, when the stuck walk finds
  its task stuck, at that park or when it is judged again (`stuck.md`,
  4 to 6). The entry's taking spends it.
- **Then every 30 minutes** while it stays owed. Each holding keeps its
  **pace mark,** the latest of: its hearing, a fence taking its
  reminder or met entry, and its last deferral's end (`deferrals.md`,
  4). An owed holding with no reminder pending is due a reminder 30
  minutes after its mark, whatever the stuck walk says. One due while
  its holder is idle is reminded then; one due while a run of the
  holder is live or coming is reminded at that run's park.
- **Coalesced, one wake a holder.** The tasks child keeps one alarm per
  holder, at the earliest due among its owed holdings. When it fires,
  every holding of that holder due by then gets its reminder entry,
  numbered together in that decision, sharing one activation. After a
  restart the alarms are armed again from the marks, and what is
  overdue is due at once.
- **No try spent,** no hold, the task due as soon as it can claim
  (`deferrals.md`, 5): a reminder asks the same holder again.
- **A deferral silences it.** A deferred holding is not owed, so it is
  never reminded. Met, its met entry wakes the holder instead
  (`deferrals.md`, 4), and its taking moves the mark. Dead, the holding
  is owed again from that instant: a connector holding is due its
  reminder at once; a question is judged again by the stuck walk
  (`stuck.md`, 6), and otherwise due 30 minutes on.
- **Who is reminded:** a connector holding's holder, any agent task; a
  proposal's or an escalation's, the task it waits for; a kept
  message's, a task that keeps words; a question's holder only where
  the question rule wakes it (`stuck.md`, 4; `lifecycle.md`, 2).
- **The bound wins.** A question's reminder that would be made at or
  after its bound is not made: the pass-up comes first in that decision,
  as a met deferral's does (`deferrals.md`, 4, *At equality the bound
  wins*). A proposal's or an escalation's stall is its bound so
  (`proposals.md`, 7).
- **Dead, due at once:** a holding of any owner but questions whose
  deferral dies is due its reminder at once (`deferrals.md`, 4).
- **Its words:** a question's as `deferrals.md`, 5 gives them; a
  connector holding's `You heard SUBJECT and left it: settle it or defer
  it.`, from the same sender as its entry; a proposal's, an escalation's
  and a kept message's as `proposals.md`, 7 and `messages.md`, 2 give
  them.

## 7. Questions as holdings

- **Their seen fact is their heard fact,** recorded on the question's
  holding with its receipt (4), at its first holder and at each task it
  passes up to, each its own generation (2).
- **Their deferral** is the holding's (`deferrals.md`), `message`'s
  `defer` form unchanged.
- **Their reminder** is the holding's (6): at the park, as the stuck walk
  judges, then at the 30-minute pace until the bound passes the
  question up.
- **Kept as theirs:** who may answer, the asker's credit, the room an
  answer keeps, the bound and pass-up (`messages.md`, 2), the stuck
  walk's edges and the question rule (`stuck.md`, 2 to 4).
- **A party holds none,** as `deferrals.md`, 2 says.

## 8. A connector's side

What crosses between a connector and jig's core for its holdings, on
the topics capability (`../connectors.md`, 2), each within one decision:

- **`hold`,** unasked: `{ task, subject, generation, line, wakes }`,
  started, started again, repeated or ignored as 2 says; `wakes` a bool,
  `= true`, `false` for a quiet holding (3). A repeat of the kept
  generation changes nothing, its `wakes` too.
- **`settle`,** unasked: `{ task, subject, generation }`, ending the kept
  generation (5), or ignored.
- **`defer`,** unasked, made on its holder's behalf by the holder's own
  call to the connector's tool: `{ task, subject, generation, attempt,
  until, words }`, admitted or refused as `deferrals.md`, 3 says. The
  holder may defer it with `message`'s defer form too, naming its
  subject (`deferrals.md`, 3), and the owner then hears `deferred`
  alone.
- **`holding`,** a notification to the owner, `{ holder, subject,
  generation }` with one of:
  - `heard { attempt, at }`: the receipt (4), in the fence's decision;
  - `refused`: its `hold` was refused (2), in that decision;
  - `ended`: its holder ended, in the decision that ended it (2);
  - `deferred { attempt, until, words }`, or `defer_refused` naming the
    check that failed (`deferrals.md`, 3), answering its `defer` in that
    decision, so the connector answers the call that asked it there too;
    `deferred` alone, unasked, where the holder's `message` deferred it,
    in that decision, so the owner keeps what it waits for and why as it
    would for its own `defer`;
  - `deferral_ended { met }`: its deferral ended, met (`true`) or dead
    (`false`, past six hours or its condition gone, `deferrals.md`, 4),
    in the decision that ended it, the holding owed again (5), so the
    owner can say which state each holding is in; none for a deferral its
    owner's `settle`, a later generation or its holder's end ended, nor
    for one a later `defer` replaced, which `deferred` answers.

A connector that sends none of these is told none of them, so a
connector of the previous build hears nothing new.

## 9. Kept

- **Added, never moved** (`skein/docs/design/data/codec/layouts.md`; `../../protocol/store/layouts.md`, 5.6):
  a connector's holdings are an added list member of the task record in
  the tasks family's schema, empty by default and `droppable`, each
  with its owner, subject, generation, line, entry number, state and
  whether it wakes, an added member `= true`, so the previous build's
  rows wake as they did; a
  question's holding stays where it is (`deferrals.md`, 7) and gains
  its receipt and pace mark as added `droppable` members, `none` by
  default.
- **The previous build's seen fact** is read as heard by an unknown
  attempt at the first restore of this build, its pace mark that
  instant, so an owed question is reminded at most 30 minutes after the
  upgrade. This build still writes the seen fact, as whether the
  holding is heard, so the previous build reads it on the way back.
- **Never stored:** the `holding` ask and the `hold` and `settle` ups
  are values within one decision, and the `holding` message kind is
  projected, never written as an inbox word or an activity line, as the
  other entry kinds are (`deferrals.md`, 7).
- **A restart** keeps every holding, its entry's number and its pace
  mark, and arms each holder's alarm again (6).
- **One decision for both halves:** a fence and its receipt, a settle
  and the retiring of its entries, are committed together.

## 10. Open questions

- Questions as *What you hold*'s first kind (the draft, 6): the waiting
  section's open questions (`../engine/briefs.md`, 1.2) moving into it.
  Until then a question is listed there and offered by its word, its
  passed-up entry and the page, as 3 says; so are proposals,
  escalations and kept messages, each in its own section of the brief
  and offered by its entry or its inbox message alone.
- The owner's coalesced signal and its backstop, with its six hours (the
  draft, 8), are each owner's: temper's findings keep theirs
  (`temper/docs/design/domain/areas.md`, 5).
- A reminder inside the run, before it parks (`deferrals.md`, 8).
