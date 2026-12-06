# hint-backstop: what a task is handed to do is never lost or forgotten

Draft, 2026-12-01, on the user's word, revised the same day after its review round and the user's rulings: an item a run received but left unhandled is reminded, the backstop keeps one fixed pace for every holder, and a person's inbox is out of scope. On 12-01 the triager held a red for two hours without knowing, because a second finding's news replaced the first's before any run read it, and nothing checked. A model's run can also receive work and leave it unhandled. `deferred-questions.md` built the cure for one kind of work, questions: an exact seen fact, a deferral naming what it waits for, one reminder, and the bound as the backstop. This draft makes that shape the engine's one way to hand a task work, with the owner's durable record as the truth and the inbox as the wake, as jig's connectors keep the world: hints for speed, reads for truth, polling behind them (`jig/docs/design/domain/connectors-facts.md`, 1.1 and 1.2).

## 1. In one page

1. **A holding** (3) is a piece of work an owner hands a task: a finding to triage, a red to repair, a question to answer. Its owner keeps it, durably, from the moment it assigns it, sent or not.
2. **Heard, an exact fact** (4): a holding is heard when a committed fence of its holder's run took an offer naming it, at its version. Only what the offer named counts. jig gives the owner the receipt in the fence's decision.
3. **Three states** (5): **settled**, the owner sees it handled; **deferred**, the holder said not now, why and until what; **owed**, heard and neither.
4. **The holder sees what it holds** (6): every run's brief lists its owed and unheard holdings from the owners' records, a bounded page oldest first, as a run sees its open questions today. Inbox news only wakes it.
5. **Reminded** (7): an owed holding wakes its holder at the park after it was heard, then every 30 minutes while it stays owed, the backstop's pace. A met deferral wakes it too.
6. **The backstop** (8): every 30 minutes, the same for every holder, each owner signals again what it handed out and no run has heard, and records a delivery it couldn't make. After six hours unheard, it stops trying and the holding reaches a person.
7. **Questions come first** (9): deferred-questions' seen fact, deferral and reminder move onto the shared holding, with the question's bound and pass-up kept as its own.
8. **Where it applies** (10): findings, direct reds, a copy's repair approvals and failed saves, questions, proposals and escalations are holdings; landing steps, forge topics, watches, timers and amendments stay hints; a person's inbox stays out (11).

## 2. Where it starts

| What happened | Why it went on | Section |
|---|---|---|
| 12-01 07:47:40Z: after-landing run 106 filed red 2/174 and flake 2/175 to the triager, task 17817, in one decision. Run 35136 was offered 2/175's news alone, dropped it and parked; 2/174 waited until a person's message at 09:45Z | Findings news shared one merged slot per subscription (`temper/docs/design/domain/areas.md`, 5), and the triager's charter asks it to read what it holds, which its run didn't do. Nothing in code knew 2/174 was never heard | 3, 4, 6 |
| No wake came within the 30-minute news pace | Pacing looks only at entries still waiting (`jig/docs/design/domain/tasks/messages.md`, 3); the replaced entry was gone | 8 |
| Change 28882 (12-01) sends findings news with `each`, one entry a finding while the inbox has room | A stopgap: past the room the merged slot still keeps only the newest text, and nothing reminds an item heard but left | 6, 7 |
| `deferred-questions.md` (11-30) records whether a question was seen, lets a run defer it, and reminds once | Questions only (its section 3); findings, reds, approvals and decisions each keep their own rule or none | 9, 10 |
| A survey of every kind of work an agent is told (12-01) | Questions hold a seen bit, directing words a recorded rule, results and answers kept room, proposals an exact read; news and notices hold nothing, and the largest hole is work arriving as news whose units matter one by one, a red above all | 10 |

## 3. A holding

Narrowed by `temper/docs/design/draft/waits-and-proofs.md`, 8: a finding routed to a goal starts no holding there; it is part of the goal's acceptance, which its closer checks.

- **Who and what:** an owner (a connector, such as temper's findings, or jig itself for questions and proposals), a subject the owner names in at most 64 bytes (`2/174`, a question's number), the holder task, and a **generation** the owner advances each time the holding starts again: filed, handed back, reopened after a repair. Receipts, deferrals and reminders are kept per generation, so a stale receipt or settle from an earlier holding of the same subject changes nothing.
- **Started by the assignment,** in the owner's decision that assigns the work, before and whatever any send does: a finding filed to its holder or routed to a goal, a question asked. A holding whose first signal was refused, merged away or never sent is owed all the same.
- **Ended by the owner:** settled (5), or transferred, the old generation ending as the new holder's starts, or ended with the holder, as a task that ends leaves the owner to reassign or close it.
- **Bounded by the owner's own table:** one current delivery state per holding, no history. A live holding is never evicted to make room; an owner that must drop one ends it with a stated reason.

## 4. Delivered, offered, heard

- **Delivered:** the owner's signal was admitted to the holder's inbox. A refusal (no subscription room, no inbox room) is recorded as **blocked**, not as delivered, and the backstop retries it (8).
- **Offered:** the holding, at its generation and version, is named in an attempt's exact offer set: on its own entry or on a line of the brief's page (6).
- **Heard:** a committed fence took that offer. Only the subjects the offer named count: a summary line or a count acknowledges nothing, so an item past the page is still unheard. An offered entry keeps its number and text until its fence or its attempt ends; a change gives it a fresh number, so one number never describes two payloads.
- **The owner hears of it in the same decision.** The fence's decision sends the owner a receipt, `heard { holder, subject, generation, attempt, at }`, as an ask on the owner's topic capability, and the owner's write joins that decision. jig's own holdings record it directly, as the seen fact does now (`jig/crates/jig-domain-tasks/src/questions/holdings.rs`).
- **Heard is not handled.** A fence proves the offer was in a turn that committed, not that the model acted on it: that is what owed and its reminders are for (5, 7).

## 5. Settled, deferred, owed

- **Settled,** by the owner's own act on the work, in one decision that also retires the holding's pending signals and reminders: a finding the triager routed, repaired, backlogged, dropped or handed on; a finding routed to a goal, when the goal ends and its tier judges it, or the goal hands it on; a question answered; a proposal decided. A fence that commits after a settle completes its offer and reopens nothing; a settle after a receipt still ends the holding.
- **Deferred,** by the holder: the work, why, and until what, as `deferred-questions.md`, 4 defers a question: an answer it asked for, a task's end, or a time, at most six hours ahead (the user, 2026-12-01); a deferral reaching six hours ends and the holding is owed again. A finding's `defer` is the `finding` tool's act; a question's stays `message`'s `defer` form. Met, it wakes the holder with "your deferral of 2/174 is met"; dead, the holding is owed again. A triager's queue of findings it means to group becomes deferrals with their reason, "grouping with 2/162 and 2/163", instead of silence. `waits-and-proofs.md` narrows this: a deferral names no time and no task outside the holder's work (6), a triager groups by routing together or by the backlog (7), and a finding routed to a goal is no holding there but part of the goal's acceptance (8).
- **Owed:** heard, neither settled nor deferred. So for every holding the owner can say which: unheard, blocked, owed, deferred until what, or settled.

## 6. What the holder sees

- **Its holdings in every brief.** A required brief section, *What you hold*, lists the holder's unheard and owed holdings and its met deferrals, read from the owners' records: one line each, subject and title, oldest first, within its own budget, with "and N more: `finding list --mine`" past it. Its lines are the offer: a fence that takes the brief takes the holdings it named, and no others. Deferred holdings are listed by count, with when the next comes due.
- **Questions are this section's first kind:** the waiting section that shows a run its open questions today (`jig/docs/design/domain/tasks/messages.md`, 2) becomes *What you hold*'s questions.
- **The inbox only wakes.** An owner sends one coalesced signal per holder ("you hold 3 new findings"), merged freely, carrying no work. `each` news stays a fast path where it fits, its text a copy of what the section shows.

## 7. Reminded

- **Once at the park after it was heard,** a holding left owed gives one numbered entry, always offered: "You heard finding 2/174 and left it: settle it or defer it." As the question's reminder (`jig/docs/design/domain/tasks/stuck.md`, 5), with no try spent, but for any holder, standing roles and chats included, by this age rule rather than the stuck walk.
- **Then every 30 minutes** while it stays owed (the user, 2026-12-01), the backstop's pace, coalesced: one wake carries every reminder due to that holder. A deferral silences them until it is met or dies, so a holder that means to come back later says so once rather than being woken each half hour.
- **A question's bound is a different thing:** a reminder asks the same holder again, while a question's bound, 2 hours at a task and 8 at a person, moves it to the next holder up (`bounded-waits.md`, 4.2). Questions take the 30-minute reminder like every holding, and keep their bound beside it (9).

## 8. The backstop

- **Every 30 minutes, for every holder** (the user, 2026-12-01): each owner's alarm takes its holdings delivered and not heard, blocked, or never delivered, older than one pace, and signals each holder again, its due time `since + 30 min` on the holding's own clock. After a restart, what is overdue is due at once.
- **A repeat costs nothing where the first still waits:** an owner's repeat signal of a delivery already waiting changes neither its hits, age, wake eligibility nor number. Recovering a lost one may make the holder due: that is the point.
- **Bounded:** one alarm decision takes a page of due holdings, oldest first, and leaves the rest due for the next, under the decision's own write bound.
- **Six hours, then a person:** a holding still unheard six hours after it started stops being signalled; the owner raises it to the project's people as a need, naming the holder, the work and why it was never heard (blocked, or offered and never taken), and the holder's next brief still lists it.
- **Hints for speed, the record for truth:** as a connector keeps its working set up by reading what changed, sooner when a hint arrives, with polling behind it (`jig/docs/design/domain/connectors-facts.md`, 1.1), an owner keeps its holders up the same way.

## 9. Questions, ported

`deferred-questions.md` built this shape narrowly; this draft gives it one home and moves questions onto it:

- **Their seen fact** becomes a question holding's heard receipt, at its first holder and at each holder it passes up to, each a generation.
- **Their deferral** becomes the shared deferral record, the `message` tool's `defer` form unchanged.
- **Their reminder** becomes the shared reminder, no try spent, at the shared 30-minute pace instead of once.
- **Kept as theirs:** who may answer, the asker's credit, the room an answer keeps, the bound and pass-up (`bounded-waits.md`, 4.2), and the stuck walk's edges.

So the code is one holding record in jig's task domain, used first by questions (`jig/crates/jig-domain-tasks/src/questions/holdings.rs`, `jig/crates/jig-domain-tasks/src/deferrals.rs`, `jig/crates/jig-domain-tasks/src/stuck.rs`), then by each owner as it joins, rather than a second mechanism beside the first.

## 10. Where it applies

Narrowed by `temper/docs/design/draft/waits-and-proofs.md`, 8: a finding routed to a goal starts no holding there; the goal's closer checks it instead.

Ranked by the harm a lost or forgotten one does today, from the survey of 12-01.

| What | Owner | Settled when | Kind |
|---|---|---|---|
| A finding held by the triager or an area's owner | temper's findings (`temper/crates/temper-engine-domain/src/route/findings.rs`) | it leaves `new`, or is handed on | holding |
| A finding routed to a goal, a repair goal's among them | temper's findings | the goal ends and its tier judges it, or the goal hands it on | holding |
| A red after landing whose culprit goal is live (`temper/crates/temper-engine-domain-forge/src/tiers/red.rs`) | temper's findings: every red is filed as a finding, held first by its live goal, else by the triager | as any routed finding: the goal's end, judged by its tier, sends it back to the triager if it still fails (`temper/docs/design/domain/red-repairs.md`, 5) | holding |
| A copy's repair approval and a failed documents save (`temper/crates/temper-engine-domain-forge/src/domain/copy_repair.rs`; `temper/docs/design/domain/documents/README.md`) | temper's copies | the copy acts on it | holding |
| A question asked of a task | jig | answered, or passed up | holding (9) |
| A proposal or escalation to decide (`jig/docs/design/domain/tasks/proposals.md`) | jig | decided, or passed up | holding: its own authority, verdicts and stall alarm kept, the receipt and reminder shared |
| A failed delegate's result, a requester's directing words (`jig/crates/jig-domain-tasks/src/words.rs`) | jig | recorded, as words are | holding, after the others |
| A chat's work landings and its red lines (`temper/docs/design/domain/copies/following.md`) | temper's copies | taken | holding, settled on hearing |
| Landing steps, a branch's landings, CI, a pull request's state, comments, watches, timers, amendments | each topic's owner | — | hint: the newest supersedes, and each names the read that recovers its state |
| Kept room for results and answers, a required ask, nothing-awaited | jig | their own rules | neither: already guaranteed by room or tries |

## 11. A person's inbox stays out

Once a thing is confirmed in a person's inbox, the person owns it (the user, 2026-12-01). Needs you already reads live holdings by their current holder and drops a card when its holding ends.

## 12. Across restarts and builds

- **Added, never moved** (`skein/docs/design/data/codec/layouts.md`): the holding record, its receipts and deferrals are added members and rows with defaults; `each` stays as it is through the change, and its absence is read at the owner's boundary as today.
- **Older holdings:** a finding the build before filed reads `delivery unknown`; the first backstop pass after the upgrade signals each held `new` finding once, so a few already heard come back once. Questions keep the seen fact they have, read as the holding's receipt.
- **One decision for both halves:** a receipt and the fence, a settle and the retiring of its signals, are committed together, through the root's decision as connector asks and writes already are.

## 13. How it's tested

Narrowed by `temper/docs/design/draft/waits-and-proofs.md`, 6 and 8: no case defers until a time, or starts a finding's holding at a goal.

Focused and fuzzy suites only.

- **The incident, red first:** two findings filed at once both reach the triager's next run; with one forced outside the offer, only that one is signalled again within a pace, and the heard one isn't.
- **In jig's tasks world** (`jig/tests/tasks/`): a page past its budget leaves the rest unheard; an offer whose entry changes before its fence credits only what it named; a stale receipt or settle of an earlier generation is ignored; a settle racing a fence reopens nothing; a reminder at park, then every 30 minutes, silenced by a deferral and back when it dies; a deferral past six hours refused or ended; a holding unheard for six hours raised to a person.
- **In temper's engine domain world:** holdings started by filing, routing and hand-off, including a refused subscription; settled on each of the owner's acts; the backstop's due times, page and restart; `finding defer`, its met and dead ends.
- **Questions:** deferred-questions' own tests pass unchanged on the shared record.
- **A fuzzy check across restores and full inboxes:** every holding is heard, deferred, settled or blocked-and-retried within one pace of becoming due, and no receipt is invented.

## 14. Open questions

None. A red after landing told straight to its live goal, today filed only when no goal was told, is filed as a finding every time, routed to that goal and held by it first, its message only the wake (10; the user, 2026-12-01): one owner and one record for every red, with the triager holding it once the goal ends with it still failing.
