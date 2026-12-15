# A conversation's card

2026-12-06. How a conversation the application lists answers the
questions asked of it, and asks its person about one by a card: which
conversations answer their own, what stands for their questions, the
application's act that makes a card, a procedure's card for its person,
the card's answer and its end with
its question, what a close does, how it is kept across an upgrade, and
the core world's stories that check it. Written from
`temper/docs/design/draft/answered-where-asked.md`, 4 to 6, and, for a
procedure's card, `temper/docs/design/draft/project-as-code.md`, 3. jig names no
application's tool, chat or copy here: the application judges, and
words the card. The link a card sets on its question's holding is
generic, any holder's, and `../tasks/deferrals.md`, 6.2's.

## 1. In one page

- **Listed, the conversation answers** (2). The application lists, in
  `answering_charters`, the charters whose conversations answer the
  questions asked of them. Such a question wakes the conversation, is
  no entry of its person's inbox, and is answered by the conversation's
  run or by its application as the conversation.
- **The card** (3): where the application's judgement asks the person,
  one act of the application's makes, in one commit, a person task
  beneath the conversation, addressed to its person, linked to the
  question; sets the question's escalation link to it; and defers the
  question until the task ends. Or it is refused whole, by name.
- **Answered, it wakes the conversation** (4), whose own answer then
  settles the question. The card ends with its question: a question
  settled or ended cancels its card in that decision.
- **The close** (5) cancels the conversation's cards and makes every
  question it holds its person's.
- **What it replaced:** a question held for the application's judgement,
  then released into the person's inbox (`QuestionHold`,
  `ReleaseQuestion`), retired whole (6).

## 2. Conversations that answer their own questions

- **The application's list:** `jig_domain_core_vocabulary::Config`'s
  `answering_charters`, a list of charter numbers, empty by default, a
  constant of the application's code as its other choices for the core
  are. No setting, policy or person changes it. An application that
  lists none keeps `README.md`, 5's rules for every conversation.
- **Whose:** a conversation (`README.md`, 5, *A conversation*) whose
  executor is an agent under a listed charter. Every question asked of
  it, passed to it (`../tasks/messages.md`, 5, *A message for a task
  that can never read it passes up*) or offered to it past a bound
  (`../tasks/inbox.md`, 1) is the conversation's, whoever asked it: a
  delegate, a task holding a reference to it, or a procedure's step
  (`../connectors-procedures.md`, 1.3).
- **Its person's inbox holds none of them,** under `person_answers` too
  (`README.md`, 5): the list carves the listed conversations out of the
  switch, which still governs every other question it governs. The
  question wakes the conversation and is offered to its runs
  (`../tasks/inbox.md`, 1, and `../tasks/messages.md`, 6). Its person can't answer it by its
  number: their `Answer` naming it is refused as for any question not
  in their inbox (`acts.md`, 1). It reaches them only offered past the
  conversation's bound (`../tasks/inbox.md`, 1), when they answer it
  as its holder, or made theirs by the close (5).
- **The run's own answer,** `message` in the answer form, is admitted as
  any holder's (`../tasks/inbox.md`, 1, *Who may answer*).
- **A host-tool call naming a question** (`Decoded::Staged`'s
  `answers`) is handed to the application with it, `Answering { question,
  asker, words }`, the asker's context and the question's words as its
  asker wrote them, wherever the calling conversation may answer that
  question now: it is open, and the conversation its first holder or
  its current one, whether the question waits with the conversation, in
  its person's inbox (an unlisted conversation's) or offered on past it.
  Otherwise the call is handed on with neither. The words let the
  application word a card from the question (temper's
  `domain/copies/following.md`, 5) without reading the core: jig hands
  them, as it hands the asker, in the decision that judges the call.
- **The application's answer as the conversation** (`README.md`, 5) is
  admitted by the same reading: an open question the conversation may
  answer now, listed or not. It settles the question; the asker hears
  its requester's answer, and the conversation hears no notice of its
  own answer. It is refused unknown with no conversation,
  `QuestionAnswered` naming who answered once settled, and `Reference`
  for any other question.
- **Why per charter:** an application lists a conversation only where
  its runs judge their questions as its rules say, as temper's chat
  does; another conversation's questions stay its person's to answer in
  their inbox.

## 3. The card

- **A card** is a person task (`README.md`, 7) a listed conversation
  makes, through its application, to ask its person about one question
  it holds. It is the conversation's delegate, addressed to the
  conversation's requester by person, never a role; funded by the
  conversation with no spend; with nothing beneath it; its contract an
  answer in words, a report of 4096 bytes; its spec the application's
  words. Its record keeps the **card link,** the question it serves by
  its asker and number.
- **The act:** `Hosting::ApplicationCard { to, key, project, asker,
  question, words }`, made by `Core::run_card` for a host-tool call of
  the conversation's run that the application judged, in that call's
  decision, as `Hosting::ApplicationAnswer` is for an answer
  (`README.md`, 5). `key.task` is the conversation. It needs no
  authority of the conversation's: the conversation's charter may name
  no delegate family, and the act checks the conversation's live state,
  not a role's ceiling.
- **In one commit** it:
  - makes the card, task P, its card link naming `asker` and `question`;
  - sets the question's escalation link to P (`../tasks/deferrals.md`,
    6.2);
  - defers the question at the conversation until P's end, its words
    ``asked your person as task P``, as the holder's own `defer` would
    (`../tasks/deferrals.md`, 3), where the question has a bound to
    defer; a question with none gets its link alone;
  - writes the call's part `Carded { asker, question, task }`.
- **Refused whole, by name,** nothing made, the call's part `CardRefused
  { question, why }`, the first that holds of:

  | `why` | When |
  |---|---|
  | `no_person` | the conversation's requester is no person |
  | `closing` | the conversation is closing or ended (5) |
  | `held` | the conversation is held (`../tasks/lifecycle-holds.md`, 1) |
  | `not_open` | the question is settled or has ended |
  | `not_held` | the conversation isn't the question's current holder: it was offered on past it |
  | `linked { to }` | the question's holding already carries an escalation link: a card made for it, or the holder's own question about it |
  | `room` | no room for the card in its tree (`tasks.tree_tasks`), for its result in the conversation's inbox, or for the deferral's watch among the conversation's subscriptions |

  The application words each for its run; jig answers nothing else.
- **One card a question at a time:** `linked` refuses a second while the
  first stands. A card that ended unanswered leaves its question open,
  its link cleared (`../tasks/deferrals.md`, 6.2); whether its
  conversation asks again is its application's rule.
- **Not a delegation of the run's:** the card is no batch of the run,
  so no `delegate` refusal, room of the run's batch or depth of its
  charter applies but those above; the batch check's contract floor
  holds, a report of 4096 bytes being over `REPORT_FLOOR`.
- **A procedure's card:** a procedure task whose requester is a person
  asks them about a question it holds by a card its step makes,
  `ProcedureStep.card`, a `StepCard { asker, question, words }`
  (`../connectors-procedures.md`, 1.3). It is made in the step's
  decision as the act's card is, beneath the procedure's task, addressed
  to its requester, its spec the step's words. No listing applies: a
  procedure judges nothing, and its connector words the card.
  - *Linked as `AskAbove` links:* where, as the step commits, the task
    is the question's current holder, the question open and its holding
    with no escalation link, the card's link names the question and the
    holding's link is set to it, `task P`, with no deferral
    (`../tasks/deferrals.md`, 6.2). Otherwise the person task is made
    all the same with no card link, as `AskAbove` sends its question
    with none, so a race never refuses the step.
  - *Refused whole,* as any failed check of a step: its task's requester
    no person, or no room for the card in its tree or for its result in
    the task's inbox.
  - *Its end:* its result, or its end with its question (4), reaches the
    procedure as a delegate's does; its number comes back with what the
    step made, after its batch's (`../connectors-procedures.md`, 1.3).

## 4. Its answer and its end

- **The person answers the card** as any person task, by `Answer` in
  their inbox, or declines it, "cannot be done", which fails it with
  their reason (`README.md`, 7). Its stall offers it on as any person
  task's.
- **The conversation hears it** as a delegate's result, which wakes it,
  with the deferral's met entry (`../tasks/deferrals.md`, 5): the
  card's end meets the deferral until it. The card's end clears the
  question's link (`../tasks/deferrals.md`, 6.2), and the question
  stays the conversation's to answer.
- **The card ends with its question:** in the decision that settles the
  question, by any answer, or ends it, its asker cancelled, ended or
  moved, every live card whose link names it is cancelled. No card
  waits for an answer already given or a question no longer asked.
- **First commit wins:** a question settled first cancels the card in
  that decision, and a later `Answer` to the card is refused as ended. A
  card answered first ends, and the conversation answers the question
  with what it heard.

## 5. The close

- **Its close begins** with the decision that cancels the conversation:
  with a grace, asking it to finish (`../tasks/changes.md`, 5), or at
  once. Both of its parties' paths, the person's close through jig's
  helper and the deployment's `Close` (`README.md`, 6), and a project's
  deletion, begin it so.
- **In that decision:**
  - every live card of the conversation is cancelled, whatever the close
    does with its other delegates, and the act is refused `closing` from
    then on;
  - every question the conversation holds, asked of it, passed to it or
    offered to it, becomes its person's as its asker wrote it: an entry
    of their inbox at once, which they answer as its holder; its holding
    at the conversation ends (`../tasks/deferrals.md`, 6), its deferral
    disarmed and its link cleared. This holds whether its asker moves to
    the person, stays, or is not the conversation's delegate at all, as
    a question passed up through a gathering that moves alone. A
    question whose asker the same decision cancels ends with it.
- **While its grace runs,** a question that reaches the conversation,
  asked of it, passed or offered to it, becomes its person's the same
  way in the decision that brings it, without waking the conversation.
- **A card is never moved:** a `Move` naming one is refused as not
  offered (`acts.md`, 1), so a close leaves it to the conversation's
  cancel; the deployment's close finds it funded by the conversation,
  not its person, and cancels it as any such delegate.
- **Where its requester is no person,** there is no one to make them
  for: its questions end with the conversation as any ended holder's do.
- **A held conversation** is no close: its questions wait at it, for its
  release or their bound, as at any held task. Nothing passes them to
  its person at once (the user, 2026-12-06).

## 6. Kept, and the upgrade

- **The card link** is an added member of the tasks family's task
  record, `droppable card: option CardLink = none`, `CardLink { asker:
  u64, question: u64 }`, set only by the act. A record without it is no
  card.
- **The call's parts** `Carded` and `CardRefused` are added variants of
  the core family's `CallPart`, read only by the application.
- **The hold retired:** `Config`'s `question_holds` and `QuestionHold`,
  the application's input `ReleaseQuestion`, the bound's timer, and the
  tasks family's `QuestionLine.held_until`, dropped by its tombstone.
  A question held at the upgrade is credited to its person already, so
  with its instant dropped it is in their inbox at the next start. A
  question asked after the upgrade of a listed conversation is the
  conversation's.
- **Refusals kept:** `PersonAnswers` stays, the run's refusal for a
  question waiting in its person's inbox under `person_answers`.

## 7. Testing

The core's world (`../testing.md`, 4), focused, in the suite's `cards`
stories, with the application listing the conversation's charter:

- **Its own:** a delegate's question wakes the conversation, makes no
  inbox entry, and its person's `Answer` by its number is refused; the
  run's `message` answer reaches the asker. A host-tool call naming it
  is handed over with its asker, and the application's answer is
  admitted as the conversation's. A conversation under an unlisted
  charter, and a procedure's question, behave as `README.md`, 5 says.
- **The card:** the act makes one card, its link, the question's
  escalation link and its deferral in one commit, or nothing with each
  refusal, a second act for the same question refused `linked`.
- **A procedure's card:** a step of a procedure whose requester is a
  person makes a card for its delegate's question, its link and the
  question's escalation link in the step's commit, so the question's
  bound doesn't offer it past the procedure while the card stands; the
  card's answer reaches the procedure as a delegate's result, and the
  card is cancelled when its asker is; a step for a question it doesn't
  hold makes the person task with no link; a requester no person
  refuses the step.
- **Its end:** the card cancelled when its question is answered by the
  conversation and when its asker is cancelled; a card answered first
  reaching the conversation with the met entry; a question settled first
  refusing the card's later answer.
- **The close,** on both paths: its cards cancelled and every question it
  holds its person's, a question passed up through a gathering
  included, whatever becomes of its asker; the act refused `closing`
  after it.
- **The upgrade:** a store holding a held question reopened, the
  question in its person's inbox (`jig/tests/store-codecs`).

## 8. Later

- **A guard in code on a party's answer:** jig hearing the
  application's judgement of every party's answer, not a listed
  conversation's alone (`temper/docs/design/draft/answered-where-asked.md`,
  10).
- **`person_answers` itself,** once nothing needs a person to answer a
  question asked of a task they started (the same, 10).
