# A question held for its judgement

2026-12-04. How a question asked of a conversation, one that waits in
its person's inbox (`README.md`, 5), is first held for its application's
judgement: which questions are held and for how long, what stands while
one is held, what releases it into the inbox, how the hold is kept
across a restart and an upgrade, and the core world's stories that check
it. Written from `temper/docs/design/draft/autonomy-dial.md`, 5.2 and
8, part 3. jig names no application's tool, chat or copy here: the
application judges, and gives the bound.

## 1. In one page

- **Held, then its person's.** A question that would enter its person's
  inbox as it is asked of their conversation is held instead where the
  application gives the conversation's charter a bound. While held it
  is no entry of any inbox (2, 3).
- **The application judges it:** it answers as the conversation, as it
  may today, and the question never reaches the person; or it releases
  it, and the question enters the inbox (4.1).
- **Nothing waits past the bound,** which starts at the asking: at its
  end the question is released (4.2).
- **Nor past the close:** the decision that asks the conversation to
  finish releases each question it holds, and a question whose asker
  the close moves to the person is the person's at once, as today (4.3).
- **Nor while it can't turn:** the decision that holds the conversation
  releases each question it holds, and a question asked of a held
  conversation is never held (4.4).
- **Kept** on the conversation's line for the question, as the instant
  its bound ends, and re-armed at a restart (5).

## 2. Which questions are held

- **A question is held** when, as it is admitted, all of these hold:
  - it waits in its person's inbox as it is asked: asked of a
    conversation whose requester is a person, who answers it there
    (`README.md`, 5);
  - the conversation's executor is an agent whose charter the
    application lists with a bound;
  - that bound is more than zero.
- **The application's list** is a constant of its code, as its other
  choices for the core are: `jig_domain_core_vocabulary::Config`'s
  `question_holds`, a list of `QuestionHold { charter: u32, bound:
  skein_lib::Duration }`, empty by default. The first entry naming a
  charter gives its bound. An application that lists none holds
  nothing, and its questions enter the inbox as they are asked. No
  setting, policy or person changes the list.
- **Per charter, because** an application holds a question only for
  the conversations whose runs it can judge. A conversation under any
  other charter would keep its person waiting out the bound for nothing.
- **Its instant** is the admitting decision's wall plus the bound,
  saturating, fixed then. A later build with another bound moves no
  question already held.
- **Every such question,** a delegate's own or one passed up to the
  conversation (`../tasks/messages.md`, 5), and one a procedure's step
  asks of it (`../connectors-procedures.md`, 1.3), held in the step's
  decision with the step's other writes. A question that a move makes
  its person's, asked of them and no longer of the conversation, is
  never held (4.3).

## 3. While it is held

- **No entry.** It is in no party's inbox: not listed, not counted in
  `me`, no watch's update, and no arrival for notifications
  (`README.md`, 8). The people child hears of it only once it is
  released.
- **The conversation hears it as today:** the question wakes it, and its
  runs are offered it (`../tasks/messages.md`, 2 and 6), so that it can
  be judged.
- **The run's own answer is refused,** `PersonAnswers`, naming the
  question, as for one in the inbox (`README.md`, 5). One refusal serves
  both: the run settles a question it holds only through its
  application's judgement, whose tool jig doesn't name.
- **A host-tool call of its run that names it** is handed to the
  application with the question and its asker, as one naming a question
  in the inbox is, so that the application can judge it.
- **The application may answer it as the conversation**
  (`README.md`, 5): admitted as for a question in the inbox, the answer
  settles it, and it never enters the inbox. The asker hears its
  requester's answer; the conversation hears no notice of its own.
- **Its person may still answer it** by its number, admitted as today
  (`README.md`, 5): their answer settles it, and it never enters the
  inbox. The hold keeps the question out of their inbox, not out of
  their hands, so no refusal is added for a request that names it.
- **Its asker** may cancel it, end, or be moved, as for any question:
  the question goes with it or moves with it, leaving no entry behind.
- **The asker's wait** is as for a question at its person, from its
  asking (`../engine/waits.md`, 3 and 5): the hold moves no bound of it.
  Past the party wait, the question is offered on as any question at a
  person is, the hold standing at its first link until it is released,
  so an application gives a bound well under `waits.party_ms`.
- **The conversation moved** to another party (`acts.md`, 1): the
  question stays held, now for the new requester, its instant unchanged.

## 4. Released

A release clears the hold in one decision. The question enters the inbox
in that decision as one just asked would, dated at its asking
(`README.md`, 5), and arrives for notifications as any question does
(`README.md`, 8).

### 4.1 The application's judgement

- **It answers** as the conversation (3): the question is settled, and
  released to no one.
- **It releases:** `Event::Application(application::In::ReleaseQuestion
  { conversation: u64, question: u64 })` on the application's port
  (`../engine/peers.md`, 3), the application's word that the person
  answers it: its judgement asked them, or it can't judge the question,
  for reasons of its own. Where the conversation holds that question,
  it is released. Otherwise, whether released already, answered,
  unknown or another conversation's, nothing changes. The input is
  answered nothing: the application reads where the question stands
  from the inbox and from its call's outcome.
- **Admitted as new work,** as an act on that port is: a drain may
  refuse it, and the bound still releases the question.

### 4.2 The bound

- **At its instant,** a timer of the tasks child's releases it, in the
  decision that timer fires. A restart re-arms it (5), and one whose
  instant passed while the engine was down is released at the first
  fire after the start.

### 4.3 The close

- **Asked to finish:** the decision that asks the conversation to finish,
  a cancel with a grace (`../tasks/changes.md`, 5), releases every
  question it holds, since a conversation that is closing judges nothing
  more.
- **Moved off it:** a close moves the delegates its person funds to them
  (`acts.md`, 3; `README.md`, 6), and the helper's close moves those its
  person names. A moved asker's question is then asked of the person,
  an entry at once, and never held: the hold is the conversation's, and
  the question leaves it.
- **Ended at once:** a cancel that ends the conversation at once, with
  no grace or no live turn, closes its tree as any cancel does
  (`../tasks/changes.md`, 5). A cancelled delegate's question goes with
  that delegate, as it would from the inbox.

### 4.4 Held

- **A held conversation judges nothing:** it takes no turn until its
  hold is released, so the decision that holds it, for any cause
  (`../tasks/lifecycle-holds.md`, 1), releases every question it holds:
  past its run's tries, for its budget, past a deadline or a stall, by
  its application's hold or any other. A cancel that finds it held, its
  phase then held from closing, finds nothing held.
- **Asked while held:** a question asked of a held conversation is never
  held, as one asked of a conversation in its grace is not: it enters
  the inbox as it is asked. The hold's release holds nothing again.
- **A run tried again holds on:** a run that fails and is tried again
  (`../tasks/lifecycle-holds.md`, 1, *Tries, within a task*) leaves the
  conversation live, backing off, so it may still judge within the
  bound, and the bound releases what it doesn't.

## 5. Kept

- **Stored** on the conversation's line for the question, the record by
  which the asked task keeps each question it heard
  (`../../protocol/store/README.md`, 10.7), as `droppable held_until:
  option u64 = none` in the tasks family's `QuestionLine`. It holds the
  wall instant the bound ends, or none when the question is not held.
  It is an added member read as none, so a store written before it holds
  nothing. It is `droppable`, so a plan to a layout without it drops it,
  releasing each held question at once there, the safe direction.
- **Across a restart,** the tasks child re-arms each held line's instant.
  The census of needs (`README.md`, 5, *Bounded*) skips held lines, so
  no need is restored for one.
- **The tasks child's:** the hold is the conversation's record's. The
  core reads it to admit an answer and to derive the inbox's entries.

## 6. Testing

The core's world (`../testing.md`, 4), focused, in the suite's
`held_questions` stories, with the application listing the
conversation's charter at a bound of 10 minutes:

- **A judgement that asks:** a delegate's question leaves no entry while
  the conversation holds it; the application's `ReleaseQuestion` makes
  one.
- **A step's question:** a procedure's step asking the conversation
  leaves no entry while it is held, and the bound makes one; under an
  unlisted charter, or of a held conversation, it makes one at the step.
- **A judgement that decides:** the application answers as the
  conversation; the asker hears the answer, and no entry is made, before
  or after.
- **The bound:** no entry a nanosecond before its instant, one at it,
  and the same across a restart.
- **The close:** the deployment's close moving the asker to its person
  makes one entry in that decision; a cancel with a grace of a
  conversation in a turn makes one at the cancel, before the grace ends.
- **What stands while held:** the run's own answer refused with
  `PersonAnswers`, a host-tool call naming the question handed to the
  application with its asker, and the person's answer by its number
  settling it with no entry. A
  conversation under an unlisted charter puts its question in the inbox
  as it is asked.
- **Held:** a conversation held past its run's tries makes one entry for
  its held question in the decision that holds it; a question asked of
  it while held makes one as it is asked, and its release makes none; a
  run that fails once and is tried again makes none before the bound.

## 7. Later

- **What the application reads** of a conversation's held questions, for
  rules of its own about them, is not designed here. It comes with the
  part that needs it.
