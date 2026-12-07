# A standing task's cadence

Provisional, 2026-12-06, from temper's
`temper/docs/design/draft/waits-and-proofs.md`, sections 3 and 5. A
standing task's cadence is the turns at which jig wakes it, set as data
by whoever makes or amends the task, so that no run sets a timer for
its own recurring work: a standing role's weekly report is woken by
it. It adds to `standing.md`, section 2, `messages.md`, section 6,
`changes.md`, section 1, `README.md`, section 4, `record.md`, section 2,
`../../protocol/configuration-templates.md`, section 1, and
`../../protocol/store/records.md`, section 1, each of which names it
where it applies.

## 1. In one page

- **An anchor and a period** (section 2): its turns are the anchor and
  every period after it. Only a standing task carries one, set when
  it is made, from its batch or its template, and set anew by an
  amendment.
- **At each turn** (section 3) jig wakes the task with a `cadence`
  message, a reason of its own that chooses its charter's parts.
- **Its next turn** is the first after its last turn, which its record
  keeps, so a restart near a turn neither skips nor repeats it, and
  turns missed while the engine was stopped wake it once.
- **Stored and sent** as added members, none by default (section 4): a
  task made before has no cadence.

## 2. A cadence

- **Its shape:** `anchor`, a wall instant (Unix time, nanoseconds in the
  store and milliseconds in the configuration), and `period`, a span
  from one hour to 366 days. Its turns are `anchor + k × period` for
  every whole k from 0. An anchor in the past fixes the turns' phase
  alone: temper's stock cadence is anchored at Monday 2026-12-07
  06:00 UTC with a period of 7 days, so every Monday at 06:00 UTC is a
  turn. A period is a fixed span: UTC keeps no summer time, and a
  calendar's months are no cadence (section 6).
- **A standing task's alone** (`standing.md`, section 2). A cadence
  given to a task whose `ended_by` is not `standing`, by a batch's task,
  a template or an amendment, is refused as malformed, naming the
  cadence, as a standing task of the wrong shape is refused; so is a
  period outside its bounds. A standing task may have none, and is then
  woken by its messages alone, as before.
- **Set at its making.** A party's batch names each standing task's
  cadence, or none (`README.md`, section 4). A template carries one, or
  none, which a client fills into the task it makes unless the creator
  gives another (`../../protocol/configuration-templates.md`, 1). A run's
  `delegate` makes no standing task (`standing.md`, section 2), so its
  tool takes no cadence.
- **Set anew by an amendment** (`changes.md`, section 1), by whoever may
  amend the task, or by the deployment's `AmendStanding`
  (`../people/acts.md`, 3), or proposed by a party who may not
  (`proposals.md`, section 1). The new cadence counts from the
  amendment's decision: its last turn becomes that decision's instant
  (section 3). An amendment does not clear a cadence; a task with none
  is given one the same way.
- **It ends with its task,** at its cancel, and a move keeps it
  (`standing.md`, section 3).

## 3. Its turns

- **Its last turn.** Beside its cadence, the task's record keeps its last
  turn: the turn it last woke the task for, or, before any, the instant
  its cadence was set, its making's or its amendment's decision.
- **Its next turn** is the first turn strictly after its last turn,
  computed from the record and never from when a wake was delivered,
  so it never drifts. jig arms it as it arms every instant it keeps,
  projecting the record's wall instant onto the engine's clock at each
  arming, a restore's among them.
- **At the turn,** in one decision: the task's inbox admits a `cadence`
  message holding the turn; the last turn becomes the latest turn at or
  before the decision's wall instant; and the next turn is armed. So a
  turn whose decision committed before a restart does not wake the task
  again after it; one whose decision did not commit wakes it once, at
  the restore; and several turns passed while the engine was stopped,
  or skipped by the wall clock, wake it once, for the latest of them.
- **Its message,** of kind `cadence`, comes from no party and holds its
  turn's instant. It is admitted, merged and woken as a timer's notice
  is (`messages.md`, sections 3 and 4): one unread at a time, a later
  turn merging into it and standing; one place in the inbox's room,
  reserved as the cadence is set; waking its task by its wake policy's
  `timers`. Its kind chooses parts (`messages.md`, section 6): a run it
  wakes reads the parts whose `on` names `cadence`, and is offered it
  there.
- **Its task live, held or parked:** the message waits in its inbox as
  any message does: offered to a live run whose parts offer it, judged
  again when that run ends otherwise, and kept, waking nothing, while
  a hold keeps the task from running (`lifecycle-holds.md`, section 1).
- **It awaits nothing.** A standing task is never told that nothing is
  awaited, makes no closer and is never judged stuck (`standing.md`,
  section 2; `stuck.md`), so a cadence holds nothing off.

## 4. Stored and sent

- **The record:** an agent's part keeps its cadence and its last turn
  (`record.md`, section 2), added members, none by default
  (`../../protocol/store/records.md`, 1), so a task stored before has no
  cadence.
- **The message kind:** `cadence { turn }`, an added variant of the tasks
  family's durable `MessageKind`, the turn a wall instant; the client's
  activity shows it with its turn.
- **The reason:** `cadence`, the kinds that choose parts' fourteenth, bit
  14 of a run's reasons and of a part's `on` (`messages.md`, section 6).
- **A party's batch and amendment:** each task's `cadence`, an anchor and a
  period, or none, in the engine's contract and the client's
  (`README.md`, section 4; `changes.md`, section 1); an amendment's none
  leaves it as it is.
- **A template:** its `cadence`, none by default, in the settings
  family's template and the client's merged template in `me`; in the
  configuration, `null` or `{"anchor_ms": n, "period_ms": n}`
  (`../../protocol/configuration.md`, section 9).

## 5. The world

jig's tasks world, each case focused:

- a standing task made with a cadence, woken at its first turn with the
  reason `cadence`, its run reading the part on `cadence` and offered the
  message, and woken again at the turn after, its last turn each time
  the turn it woke for;
- a turn reached while the engine is stopped waking it once at the
  restore; a turn whose decision committed before the stop not waking
  it again; three turns passed while stopped waking it once, its last
  turn the latest;
- a cadence on a task that does not stand, and a period of less than an
  hour or more than 366 days, refused as malformed at a batch, a
  template's check and an amendment;
- an amendment's new cadence counting from its decision, its next turn
  the new cadence's first after it;
- a template's cadence filled by the client into the task it makes, and
  the creator's own taking its place.

## 6. Open questions

- **Calendar cadences:** a period is a fixed span, so "the first of each
  month" or "09:00 in Berlin, summer time and all" is no cadence yet.
- **Clearing a cadence:** an amendment sets one and never clears it;
  a person who wants a standing task's turns gone sets a long period,
  until a need for none is shown.
