# Escalations

Provisional, 2026-11-30, from the escalation part of the triager-acts
draft, approved by the user that day. An escalation is a finding holder's
question to a person over one to 16 of its findings: code makes it a
person task in the line form Needs you draws as a group's card, holds
those findings while it is open and, where the answer takes the choice
it names as the repair, lets one `repair` of them start on that answer
(`red-repairs.md`, 4.1). What waits is section 8.

## 1. In one page

- **`escalate`** (section 2), by the findings' holder: a question, its
  choices with the recommended first, the group's noun and phrase,
  optionally the choice that starts a repair, and why it is asked,
  `class` or `decision`.
- **Code makes the person task** (section 3): addressed to the culprit
  goal's person where every finding names the same one, else the
  caller's own; its words in the line form; the caller's delegate.
- **Held while open** (section 4): its findings are refused their
  holder's other acts but `hand`, each refusal naming it; a finding
  that leaves its holder leaves it.
- **Its answer** (section 5) reaches the caller as its delegate's
  result. An answer that took the repair choice lets one `repair` with
  `answered` start, and that repair consumes it.
- **Kept** (section 6) by the forge, keyed by its person task's number,
  and named on each of its findings.

## 2. The act

- **`escalate`,** an act of the `finding` tool (`agent/tools.md`,
  section 7) and of `temper ctl finding escalate`
  (`../client/ctl/findings.md`, section 5), by the findings' holder
  (`areas.md`, section 7): one to 16 findings of the caller's project,
  each `new`, uncleared and the caller's, of any kind; and
  - `question`, one line of 1 to 400 bytes;
  - `choices`, 2 to 6, each one line of 1 to 120 bytes, the
    recommended first;
  - `context`, none or 1 to 4,096 bytes, no line of it beginning
    `Saw: `, `Choice: `, `Findings: ` or `Group: `, so that the line
    form reads all of it as context (`agent/agents.md`, section 2);
  - `noun`, one line of 1 to 64 bytes, and `phrase`, none or one line
    of 1 to 180 bytes: the group's (`areas.md`, section 6, *Its
    groups*), so that the `Group:` line's words stay within the line
    form's 256 bytes;
  - `repair`, none or the place, from 0, of the choice that starts a
    repair;
  - `because`: `class`, after `repair` refused it for the project's
    classes (`red-repairs.md`, 4.2), or `decision`, for the caller's
    own sort.
- **One decision:** the root checks the act, makes the person task
  (section 3) and, in the same decision, writes the escalation's record
  and each finding's `escalation` (section 6). A restart replays the
  act's answer, through the tool call's key or ctl's `--key`, and makes
  no second task.
- **Its answer:** `Escalation E made for findings P/N, P/M.`, E its
  person task's number, the findings in the call's order.
- **Refused,** nothing made, in these words, checked in this order:
  - `finding P/N is not yours: its owner is HOLDER`, as any act is;
  - `finding P/N is cleared`;
  - `finding P/N is STATE, not new`;
  - `finding P/N is in escalation E, still open` (section 4);
  - with `because` `class`, by a task: `routine repairs decide in
    project P: repair findings P/N, P/M`, where the project's classes
    now decide its repair (section 3);
  - `task T has no person to ask`, where the caller is a task that
    neither the culprit's person nor a person of its own answers;
  - a making jig refuses, in its refusal's words.

  The members' bounds are the tool's and ctl's to refuse before any
  request, as every member's are (`agent/tools.md`).

## 3. Its person and its task

- **Its person:** the culprit goal's person, where each finding's
  blame names one person across its landings' goals, the same for
  every finding (`red-findings.md`, sections 3 and 4, `Person N`);
  otherwise the caller's own: for a task, the person `decided` would
  have found for it (`forge/attention.md`, section 5, *The caller's
  person*); for a party, the project's owners, role 0, as `need ask`
  addresses them by default (`../client/ctl/tools-acts.md`, section 1).
  Where jig refuses the task to the culprit's person, the caller's own,
  in the same decision.
- **Its words,** within `tasks.spec_bytes`, in the line form
  `question::parse` reads (`agent/agents.md`, section 2):

  ```
  QUESTION

  CONTEXT

  Choice: FIRST (recommended)
  Choice: SECOND
  Findings: P/N P/M
  Group: NOUN · PHRASE
  ```

  The context and the blank line after it are absent where it has
  none, the group's line is `Group: NOUN` with no phrase, and the
  findings are in the call's order.
- **Made by a task,** it is that task's delegate, made by the root in
  the act's decision as jig makes an application's delegate for a task
  (jig's `domain/authority.md`, 6.3): a person executor; its creator,
  requester and funder the task; no spend and an authority of nothing;
  a report contract of 4,096 bytes. It is the person task a goal makes
  with `delegate` to ask its person (`agent/agents.md`, section 2), so
  Needs you draws it as a group's card (`../client/pages/needs-you.md`,
  1, *A group of findings*), and its result reaches the task as its
  delegate's and wakes it.
- **Made by a party,** it is the party's own person task, as `need
  ask`'s `Create` makes one but with that report contract, so that it is
  drawn as the same card; the party reads its answer with `task show`.
- **With `because` `class`,** by a task, the act judges the project's
  classes as `repair` does (`red-repairs.md`, 4.1): where they decide it
  is refused, saying to repair; where they ask, it writes, in its
  decision, the asked row `decided` would have written
  (`forge/attention.md`, section 5): its task the caller, its question
  the escalation's, its reach the judgement's. So the card says why it
  reached the person and offers Stop asking. Where the project's rows
  leave no room, no row is written and the escalation is still made.
  With `decision`, or by a party, no class is judged and no row
  written: a group whose `decided` call asked has its row already.
- **Why the caller's person for the class:** `repair` and `escalate`
  judge the same person's Away and `Asks: always`, so one never sends
  the triager to the other and back.

## 4. Held while open

- **Open** from its making until its person task ends.
- **Refused to the findings' holder** while it is open, each in the
  words `finding P/N is in escalation E, still open`: another
  `escalate`; `repair` without `answered`, or naming another
  escalation; `route`, `backlog`, `drop` and `blame`. `hand` is not
  refused, nor a project owner's act on a finding it does not hold. The
  caller withdraws an escalation by cancelling its person task, which
  ends it (section 5).
- **A finding leaves it** in the decision that makes it stop being its
  maker's `new`, uncleared finding: handed (`areas.md`, section 5), held
  by another after a save of kind 14 or 15, cleared by a run
  (`red-findings.md`, section 6), or triaged by a project owner. Its
  `escalation` clears and the record drops it. An escalation whose
  findings have all left stays open until its task ends, and its answer
  lets nothing start.
- **Which left, and why,** the maker learns as it carries the answer
  out: an act on a finding that left is refused in the words of the
  check it now fails (not its, cleared, not `new`), each checked before
  the escalation's own (`red-repairs.md`, 4.2).

## 5. Its answer

- **It ends** with its person task: answered, with the person's report,
  or cancelled.
- **Answered:** the answer took the repair choice where its words, white
  space trimmed at either end, are that choice's words byte for byte, as
  the card sends a chosen label. Then the escalation is kept, answered,
  its findings' `escalation` still naming it, and it holds no act any
  more: one `repair` with `answered` naming it may start for any of its
  findings (`red-repairs.md`, 4.1). An answer of other words, or one
  with no repair choice named, erases it and clears its findings'
  `escalation`.
- **Cancelled:** an answer to a cancelled escalation is no answer, as
  for any cancelled task: erased, its findings' `escalation` cleared.
- **Consumed** by the `repair` that names it in `answered`, in that
  repair's decision: erased and its findings' `escalation` cleared, so a
  second `answered` naming it finds none and is refused.
- **An answered escalation's finding** leaves it as section 4 says, or
  when another act takes it. The exception is `blame` by the escalation's
  maker that confirms the same attribution: no landing before and after,
  or the same sole `owned` or `moved` landing with the same recorded goals,
  milestones and persons. The move is recorded (`red-repairs.md`, section
  3), but its new reason does not undo the person's choice. Confirming a
  suspected landing changes the attribution and the finding leaves. On
  leaving, its `escalation` clears; an answered one left empty is erased.
- **The answer reaches** the maker as its delegate's result, as any
  person task's does: code keeps none of its words but whether it took
  the repair choice.

## 6. The store and the wires

- **The forge's record,** `Escalation`, keyed by its person task's
  number: `task`; `project`; `by`, its maker, a `Filer`; `findings`, 1
  to 16 numbers in the call's order, less those that left; `repair`,
  the repair choice's words, or none; and `answered`, whether its answer
  took it. An added record of the registered `temper-store` family, so
  no version moves and no patch comes (`../protocol/store.md`, section
  2).
- **`Finding`** (`findings.md`, section 2) gains `escalation`, none or
  the number of the open or answered escalation holding it: an added
  field, none in a finding filed before.
- **Bounded by the findings:** a finding is in at most one escalation,
  and an escalation holds a finding or is open, its person task live;
  so the records are at most the project's findings and live tasks.
- **Erased with its project,** as its findings are.
- **The finding tool** (`agent/tools.md`, section 7): `act` gains
  `escalate`, with the members of section 2, `numbers` as `repair`
  takes them; and `repair` gains `answered`. The enumeration's growth
  moves the host tools' contract to its next version, the previous
  versions' adapters handing their `finding` calls on unchanged
  (`../protocol/wires.md`, section 7). An older worker's agent, whose
  tools lack them, is refused by name and waits for a worker that has
  them.
- **The client's wire** (`../client/forge/records.md`, section 7):
  `Triage` gains `escalate`, the repair act its `answered`, and the
  triage answer the escalation made, in its next layout, unbridged
  (`../protocol/wires.md`, section 9); ctl is
  `../client/ctl/findings.md`, section 5.

## 7. The world

Focused, each failing first, in the forge domain's library tests and
the root's world (`temper-engine-domain-world`):

- made: the triager's `escalate` of two findings of one culprit makes
  one person task to the culprit goal's person, its words reading back
  through `question::parse` with the question, the choices with the
  first recommended, the findings and the group; to the triager's
  person where two findings name two persons, or where jig refuses the
  culprit's; a party's to role 0; each of section 2's refusals, writing
  nothing; a restart mid-decision making it once;
- held: `route`, `backlog`, `drop`, `blame`, `escalate` and `repair`
  refused while it is open, naming it; `hand` taken, the finding leaving
  it; a clearing run and a save of kind 14 making a finding leave it;
- answered: an answer of the repair choice's words keeps it, one of
  other words and a cancel erase it, and the links follow;
- with `because` `class`: the asked row written for the triager's
  person, and the refusal where the classes decide.

Fuzzy: random escalations, answers, cancels, hand-offs, clearings,
saves and repairs keep each finding in at most one escalation, each
escalation's findings naming it, and none of section 4's acts taken by
the holder on a finding of an open one.

## 8. Later

- **Escalations on the findings page,** with a withdraw act; until
  then, the person task's card and `task cancel`.
- **The triager's sort recorded on the finding,** so that a person
  reads why it asked (the draft's Later).
