# Finding holdings

Provisional, 2026-12-01, from `../draft/hint-backstop.md`, sections 5,
6, 8, 10's finding rows, 11 and 12. Each finding a task holds is a
holding of jig's (`jig/docs/design/domain/tasks/holdings.md`), temper's
findings its first connector owner: started in the decision that
assigns the finding, heard when a fence of its holder takes it, settled
by the act that handles it, deferred by its holder, and signalled again
by the findings' backstop until it is heard, or raised to the project's
owners after six hours. The finding's record keeps its holding's one
current state. Why: on 12-01 the triager never heard finding 2/174,
since 2/175's news replaced its news in the findings topic's merged
slot, and nothing knew it was unheard (the draft, 2).

## 1. In one page

- **A finding's holding** (2): subject `finding P/N`, its holder the
  task the finding is with, a generation the finding advances each time
  its holding starts, and a line of its kind, severity, area and title.
- **Started by its assignment** (3): filed, handed on, routed, sent back
  from a goal, reopened, moved to a new owner, or out of an escalation:
  in that decision, whatever its news does.
- **Its state** (4): unheard (delivered or blocked), owed, deferred
  until what, or settled; `delivery unknown` for a finding a build
  before this one filed.
- **Settled** (5) by the act that handles it, a routed goal's end, or
  its moving to another holder.
- **Deferred** (6) by its holder's `finding defer`, at most six hours
  ahead.
- **The news only wakes** (7): areas.md, 5's news stays, a hint; the
  holding is the truth, and the holder's brief lists it.
- **The backstop** (8): every 30 minutes a page of unheard holdings is
  signalled again, one news a holder, a blocked one retried; six hours
  unheard, one is raised to the project's owners in Needs you.
- **Read** (9): the `finding` tool's and `temper ctl`'s `show` and
  `list` print each holding's state.
- **Kept** (10) as an added member of the finding's record.

## 2. A finding's holding

- **Its owner** is temper's findings, through the forge connector's
  `hold`, `settle` and `defer` (`jig/docs/design/domain/tasks/holdings.md`,
  8); the root makes them, as it makes the findings' news.
- **Its holder** is a task: the finding's holder by `areas.md`, section
  4's rule while it is `new`, or the goal it is `routed` to, while that
  goal is live. A party or a role holds no holding: a person's findings
  are their Needs you's (`areas.md`, 5; the draft, 11). A finding in
  `backlog` or `dropped`, or cleared (`red-findings.md`, 6), has no live
  holding.
- **Its subject** is `finding P/N`, the project's and the finding's
  numbers, as `finding 2/174`: so jig's words for it read whole, `You
  hold finding 2/174: …` and `You heard finding 2/174 and left it:
  settle it or defer it.`
- **Its generation** is the finding's own count, from 1, one more each
  time its holding starts (3), never reused, kept on the record after
  the holding ends. A receipt or a news naming another generation than
  the one the record keeps changes nothing.
- **Its line** is `KIND, SEVERITY, AREA: TITLE`, AREA as `area NAME` or
  `no area`, as `areas.md`, 5's news's second line has them: `red, high,
  no area: Red after landing on main: tier slow`. Cut to 256 bytes at a
  character boundary, it is one line, since a title has no control
  character (`findings.md`, 2).

## 3. Started by its assignment

In the decision that writes the finding, before and whatever its news
does, the root sends the next generation's `hold` wherever that
decision gives the finding a task holder:

- **filed** (`areas.md`, 5): its holder by the rule, `new`;
- **handed on** (`hand`): its new holder, even where the same task holds
  it again, since the why is new;
- **routed** to a goal, by `route` (`findings.md`, 6), by `repair`
  (`red-repairs.md`, 4), or as a red is filed under `wait: cleared`
  (`red-findings.md`, 2): the goal;
- **sent back** from a goal's end (`red-repairs.md`, 5.3), or **read
  back** `new` from its issue (`findings.md`, 3): its holder by the rule;
- **moved** to a new owner (`areas.md`, 5, *An owner changed*), by a
  save, a landed areas file, or its holder task's end: the new holder,
  where it is a task;
- **out of an escalation** (`escalations.md`, 5): at the end of the
  escalation's person task, each of its findings still its maker's
  `new`: their holder.

Where the finding had a live holding at another holder or of an earlier
generation, that one is settled (5) in the same decision, so a finding
has at most one live holding. jig admits the `hold`, and the holding is
**delivered**, or refuses it, `holding { refused }` in that decision,
and it is **blocked** (`jig/docs/design/domain/tasks/holdings.md`, 2:
its holder no live agent task, or holding `tasks.inbox_messages` live
connector holdings). A holder refused the findings topic's subscription
(`areas.md`, 5) still has the holding delivered: a holding needs no
subscription and takes no inbox room, so only its news is lost (7).

## 4. Its state

One current state on the finding's record, no history:

| State | Meaning | Becomes so |
|---|---|---|
| unheard, delivered | its `hold` admitted, no fence has heard it | at its start (3) |
| unheard, blocked | its `hold` refused | on `holding { refused }` |
| owed | heard, neither settled nor deferred | on `holding { heard }`, kept with its attempt and instant; on `deferral_ended` |
| deferred | its holder deferred it, until what and why | on `holding { deferred }` (6) |
| settled | handled, or no longer this holder's | 5 |
| delivery unknown | open and a task's, filed by a build before this one | read so until the backstop's first pass (10) |

An unheard holding is also **raised** once six hours pass unheard (8),
until it is heard, deferred, settled or starts again.

## 5. Settled

In the decision of the act, the root sends the `settle` of the kept
generation and the record says settled:

- **an act on the finding** by its holder or a project owner
  (`areas.md`, 7): `route` and `repair`, the goal's holding starting
  (3); `backlog`; `drop`; `hand`, the new holder's starting; `escalate`,
  the escalation holding the findings while it is open
  (`escalations.md`, 4), their holding starting again at its end (3).
  `blame` moves blame alone and settles nothing;
- **a routed goal's end:** jig ends the goal's holding with the goal and
  tells the owner `ended` (`jig/docs/design/domain/tasks/holdings.md`,
  2), and the record says settled; the holding never holds off the
  goal's closer, nor does its deferral (6), whatever it waits for
  (`jig/docs/design/domain/tasks/lifecycle-endings.md`, 3), so the goal
  closes and lands with it; the goal's tier then judges a red
  (`red-repairs.md`, 5), and one sent back starts again at its holder
  (3);
- **its holder's end** while it is `new`: settled on `ended`, and its new
  holder's started where the rule now gives a task (3);
- **moved** to another holder (3), or **left** its holder: cleared by a
  run, its state changed on the forge (`findings.md`, 3), or erased.

A fence that commits after a settle reopens nothing (the same, 5).

## 6. Deferred

- **`finding defer`,** an act of the `finding` tool (`agent/tools.md`,
  7) by the task that holds the finding's live holding: its `number`,
  `until` (an answer it asked for, `answer`, or the end of a task of its
  own work, itself or one of its live delegates, `task`; never a time,
  jig's `domain/model.md`, 12), and `why`, 1 to 200 bytes on
  one line. The root sends jig the holding's `defer`, naming the call's
  attempt, and answers the call from jig's answer in that decision
  (`jig/docs/design/domain/tasks/deferrals.md`, 3): `Deferred finding P/N
  until UNTIL: WHY`, or the refusal in the words its check gives, so an
  `at` and a task outside its work are refused there.
- **Refused before jig** where the caller holds no live holding of it:
  `finding P/N is not yours: its owner is HOLDER` (`areas.md`, 7) where
  another holds it, `finding P/N is held by no task` where none does.
- **Or by its holder's `message`,** the defer form naming `finding P/N`
  (`jig/docs/design/domain/tasks/deferrals.md`, 3), which jig admits and
  answers itself: the owner hears `holding { deferred }` with what it
  waits for and why, unasked, and the record says deferred as `finding
  defer` leaves it.
- **Met,** jig's met entry wakes the holder (`your deferral of finding
  2/174 is met`); **dead,** past six hours or its condition gone, the
  holding is owed again; either way the owner hears `deferral_ended`
  and the record says owed.
- **A triager's queue** of findings it means to act on together is
  deferrals with their why, `grouping with 2/162 and 2/163`, rather
  than silence (`areas.md`, 6).

## 7. The news only wakes

- **The news stays** as each assignment's wake: `areas.md`, 5's words
  and `findings.md`, 6's, `each` while the holder's inbox has room,
  merged past it, a hint. A news merged away, or never sent for want of
  a subscription, loses nothing: the holding's entry and the holder's
  brief's *What you hold* (`jig/docs/design/domain/engine/briefs.md`,
  1.5) offer the finding.
- **The entry wakes its holder** at once, whatever its wake policy
  (`jig/docs/design/domain/tasks/holdings.md`, 3), so a finding reaches
  a paced standing role at once.
- **Reminders are jig's:** an owed finding is reminded at its holder's
  park and every 30 minutes after (the same, 6), until it is settled or
  deferred.

## 8. The backstop

- **Its pace** is 30 minutes, for every holder alike (the user,
  2026-12-01).
- **Due:** an unheard holding, delivered or blocked and not raised, is
  due 30 minutes after its start, then 30 minutes after each signal,
  its own instant kept on the record, so that after a restart what is
  overdue is due at once. A finding of `delivery unknown` is due at
  once (10).
- **A page a decision:** the forge keeps one wall deadline, the earliest
  due; past it, one decision takes the 32 due holdings due earliest,
  ties by project and then number, and leaves the rest due for the next.
- **Each one:**
  - six hours or more since its start: **raised** (below), and neither
    signalled nor retried again;
  - blocked: its `hold` sent again, the same generation, since jig kept
    nothing of it, so it is delivered or blocked anew;
  - delivered: in its holder's signal;
  - then due 30 minutes on.
- **One signal a holder:** each holder with delivered holdings in the
  page hears one news, through its findings subscription, made as
  `areas.md`, 5 makes it, class `Wakes`, merged (not `each`), carrying no
  work: `You hold K findings not heard yet: finding P/N1, finding P/N2.`
  (`1 finding`), its subjects in order, cut to `tasks.message_bytes`
  with `and J more`. A repeat whose words are those of the merged news
  still waiting changes nothing (`jig/docs/design/domain/tasks/messages.md`,
  2); one that recovers what was lost may make the holder due, which is
  its point. With no subscription to be had, nothing is sent: the
  holding's entry still offers it at the holder's next run.
- **Six hours, then a person:** raised, a holding is shown to the
  project's owners (role 0) in Needs you, naming its holder, the
  finding, and why it was never heard: `blocked`, its last `hold`
  refused, or `offered and never taken` (9); its holder's next brief
  still lists it where it is delivered. The card leaves when the
  holding is heard, deferred, settled or starts again.
- **Not the backstop's:** owed holdings, which jig reminds (7);
  deferred ones, which their deferral wakes; settled ones.

## 9. Read

- **The `finding` tool's and `temper ctl`'s `show`** print, after the
  filer's line, `holding: task T, generation G, STATE`, STATE one of:
  `unheard since TIME`, `blocked since TIME`, each with `, raised to the
  project's owners` where raised; `owed: heard by attempt A at TIME`;
  `deferred until UNTIL, because WHY`, UNTIL `the answer to question
  Q`, `task T ends` or `TIME`; `settled`; or `delivery unknown`. A
  finding no task holds prints no such line. TIME is as each print
  writes its other instants.
- **Their `list`** gives each row its state after its holder: `unheard`,
  `blocked`, `owed`, `deferred until UNTIL`, `settled`, `delivery
  unknown`, or `-` where no task holds it.
- **Needs you:** the forge's `findings` read with `mine`
  (`../client/forge/records.md`, 7) lists, for a party holding role 0
  of the project, each of its raised findings as well as their own,
  each a card whose reason names its holder and why
  (`../client/pages/needs-you.md`, 1, *Why it reached you*).
- **The row carries it:** a finding's read row has its delivery, the
  state above with its holder (`../client/forge/records.md`, 7), none
  where no task holds it.

## 10. Kept

- **Added, never moved** (`skein/docs/design/data/codec/layouts.md`):
  the finding's record (`findings.md`, 2 and 9) gains its holding as an
  added member, none by default: its generation, its holder, the
  instant its generation started, its state, its next due instant, and
  whether it is raised. A finding filed by this build always keeps one,
  holding no task where no task holds it, so none is a build before
  this one's alone.
- **Delivery unknown:** a finding with none, `new` and a task's by the
  rule, reads `delivery unknown`, and is due at once at the backstop's
  first pass, which starts its holding (3), generation 1: its entry is
  its one signal, so a few already heard come back once. One with none
  that no task holds is given a holding of no task there. One `routed`
  with none reads `delivery unknown` and is never signalled: its goal's
  end judges it as before.
- **A restart** keeps each holding on its record and jig's side on the
  holder's; the backstop's deadline is armed again from the due
  instants.
- **One decision for both halves:** jig's receipt and the record's
  owed, a settle and its `settle`, a start and its `hold`, are written in
  one decision, through the root's, as the forge's other asks are.

## 11. The world

Focused and fuzzy suites only (the draft, 13), in temper's engine
domain world (`temper/tests/engine/domain/`):

- **The incident, red first:** two findings filed in one decision both
  reach the triager's next run and are heard; with one forced outside
  the offer, past its page and its brief's budget, only that one is
  signalled again within a pace, and the heard one never is.
- **Focused:** holdings started by filing, routing, a hand-off, a return
  and a moved owner, with their generations, a refused subscription
  leaving one delivered and a refused `hold` leaving one blocked;
  settled by each act of 5 and a routed goal's end; the backstop's due
  instants, its page of 32, a blocked one retried, a restart making the
  overdue due at once, a repeat changing nothing, and the six hours'
  raise and its card; `finding defer` admitted, refused past six hours,
  met and dead; a red told to its live goal filed as a finding the goal
  holds, and back to the triager when the goal ends with it still
  failing; `delivery unknown` signalled once; `show` and `list`
  printing each state.
- **Fuzzy:** random filings, hand-offs, routes, triage, defers, restores
  and holders' inboxes filled: at each quiet point every holding is
  heard, deferred, settled, or unheard and signalled or retried within
  one pace of coming due, and every receipt the record keeps names an
  attempt of its holder whose fence took the holding's offer.

## 12. Open questions

- **A goal handing on what is routed to it** (the draft, 10): a goal may
  defer its routed findings; `hand` stays its holder's and a project
  owner's (`areas.md`, 7).
