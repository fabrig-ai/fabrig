# deferred-questions: a task says why it can't answer yet, and waits for that

Draft, 2026-11-30, on the user's word. A question a task saw and can't answer yet wakes it again every time it parks, with nothing new to act on. This draft lets the run defer the question, naming what it waits for and why. temper watches that, wakes the task when it happens, and shows the deferral to everyone waiting on the answer. The question's own bound stays behind it as the backstop. Its reasons are in [deferred-questions.notes.md](deferred-questions.notes.md).

## 1. In one page

A delegate asks its coordinator a question the coordinator can't answer yet: it has passed it up and waits for the answer, or it waits for a task, or for a person. The coordinator parks. jig judges the open question again as the run ends, and the stuck check makes the task due on it. The next run finds nothing new and parks again. On dev.fabrig.ai, two coordinators did this three times in a row in two days. Nothing ended it but other words arriving.

1. **Seen and unseen** (3). A question is seen in a holding once a fence of the holder's run took it, an exact fact the core records. A message never seen keeps today's rules.
2. **A question can be deferred** (4). A run that can't answer a question yet says so with `message`'s `defer` form: the question, what it waits for and why. It can wait for the answer to a question the task asked, a task's end, or a time. The act installs the wake it waits for.
3. **The deferral wakes the task, not the question** (5). While deferred, the question makes no wake of its own. When what it waits for happens, the task is made due for it, and the next run gets the question back first. A deferral that can no longer be met ends, and the question is judged as one left open.
4. **A seen question left open without a word gets one reminder** (6). The stuck check's wake becomes once per holding, with no try spent, and says "answer it or defer it". After that, only the question's bound moves it.
5. **The bound is the backstop** (7). A deferral moves no bound. The question still passes up as bounded waits made it, and its new holder starts afresh.
6. **Everyone waiting sees why** (8). The asker's wait, the holder's document, `read_task` and the waits list name the deferral: "deferred: waiting for …, because …".
7. **The stock charters ask for it** (9), and the worlds count that no question wakes its holder more than once unasked (10).

It replaces the pause `jig/docs/design/domain/tasks/messages.md` 3 specifies for a park that wakes at once, which its status records as not built.

## 2. Where it starts

| What happened | Why it went on | Section |
|---|---|---|
| Coordinator 21405 (11-29) left delegate 24170's question 248985 open while it waited for the user's ruling on a budget. Three runs in a row were woken by the same question within a tenth of a second of parking. Each read its brief, found nothing new and parked, at a cost of 228, 787 and 1,194. | An open question is among every run's reasons, and one left open by a run that parks idle wakes the task again (`jig/docs/design/domain/tasks/messages.md`, 2, *Open questions stay in front of it*). The stuck check makes the task due on it, spending a try, wherever its walk finds no way forward (`jig/docs/design/domain/tasks/stuck.md`, 4 and 5) | 5, 6 |
| Coordinator 25060 (11-30) did the same with question 251516, which it had passed up | The question it asked upward is a new question of its own. Nothing ties the two, so the walk can't see that the first waits on the second | 4, 5 |
| A scan on 2026-11-30 of the last 30 ended goals and every live goal, with their delegates: 12 of 296 tasks were woken again at once by the same message after parking | The pause specified in `jig/docs/design/domain/tasks/messages.md` 3 was left out of the 11-19 merge and never built (`jig/docs/design/domain/tasks/messages.status.md`) | 1 |
| Goal 23437 (11-29) waited three hours on a question its requester had answered, and its milestone heard nothing | A run read the answer mid-run and wrote its report as still waiting. Nothing showed the asker what the question was waiting on | 8 |

## 3. Seen and unseen

- **Seen, an exact fact.** A question is **seen** in a holding once a committed fence of an attempt of its holder took the question's word or entry, by its number among the attempt's exact offers (`jig/docs/design/domain/tasks/messages.md`, 2, *Carried whole and read oldest first*). The core records it in the fence's own decision. What a run's parts cover, or the brief's waiting section rendering the question, never makes it seen. Once seen in a holding it stays seen: later runs find it in their waiting section, and the fact doesn't have to be renewed.
- **A holding** is the question at one holder: its first holder, the task it was asked of; or a task it was passed up to (7).
  - At its first holder, the seen fact, the reminder's once (6) and a deferral (4) are kept on the question's position.
  - At a task it passed up to, they are kept on the asker's offer of it, with that holder's entry number (`jig/docs/design/domain/tasks/messages.md`, 2, *A question left past its bound passes up*). The fence takes the entry by its entry number; the acts name the question by its own number.
- **Unseen, it keeps today's rules.** A question never seen in its holding, and every other message, is judged as today when the run ends, by its kind's policy (`jig/docs/design/domain/tasks/messages.md`, 2, *Refused or unread, a message stays*, and 3). This draft changes nothing for them.
- **Words keep their own rule.** Unrecorded words wake the task once, and a run records them with `mark_read` or a note (`jig/docs/design/domain/tasks/lifecycle.md`, 2; `jig/docs/design/domain/tasks/messages.md`, 2, *Words that direct it stay until a run records them*). Proposals and escalations an agent holds keep their stall clocks. This draft defers questions alone (12).

## 4. Deferring a question

- **The act:** `message` gains a fourth form, `defer`, beside `words`, `question` and `answer` (`jig/docs/design/domain/engine/executors-tools.md`, 1): `{"target": ASKER, "form": "defer", "question": N, "words": WHY, "until": UNTIL}`. `target` is the question's asker and `words` the reason, at most 200 bytes of plain words for a person, so a view's line holding both fits. It sends the asker nothing (8).
- **Admitted** for an open question N held by this task, at its first holding or passed up to it, whose asker has a bounded `question` or `party` wait for it (`jig/docs/design/domain/engine/waits.md`, 4 and 5). A question with no bound has no backstop, so it is refused with words saying to answer it or ask the requester. Naming N is the run's own act, so the act needs no seen fact: a run may read a question and defer it in the same turn. Refused otherwise, naming why: not open, not held here, no bound, or an `until` that can't be met.
- **What it can wait for,** each checked as its condition is installed, all in the act's own commit:
  - `{"answer": Q}`: the answer to Q, an open question this task asked. It is met when Q's credit is settled, also after Q passes up, and dead when Q ends unanswered. This is the coordinator's case: it passed the question up, or asked its own requester.
  - `{"task": T}`: task T's end. The act installs a watch of T owned by the deferral, admitted by the watch's own rule: a live target, read access by reference or the project's role, and room for the subscription and its notice (`jig/docs/design/domain/tasks/messages.md`, 4). Each failing check names itself in the refusal. A delegate's result, a person task's answer and a change landing are all a task's end. It is dead when the watch ends unreadable.
  - `{"at": TIME}`: an instant after now and before the question's bound. The act installs a timer owned by the deferral.

  `waits-and-proofs.md`, 6 withdraws `at` and narrows `task` to the holder's own work: itself, its delegates, or a task the asker's `after` names.
- **No circle of deferrals.** A deferral is refused where it closes a circle, such as A deferring its question until B's answer while B defers B's until A's. It is checked as dependencies are when made (`jig/docs/design/domain/tasks/holds.md`, 7). A circle closed later by another edge ends the deferral dead (5).
- **One deferral a question in a holding.** A later `defer` of the same question replaces the earlier one. Its condition is disarmed in the same commit, so a late completion of the old one can't end the new.
- **Kept with the holding** (3): the `until`, the reason, the *since*, the attempt that made it, its condition's identity, and whether it was met.
- **One landing with its declaration.** The form ships in one landing with everything the host-tools contract needs: its schema, the next version's kept text, the adapters from every version at or above the floor, its routing and its coverage test (`../protocol/wires.md`, 7; `../domain/agent/declarations.md`, 4). An attempt on an older contract can't defer. The rules of 5 to 7 apply to every attempt alike, so it gets the reminder (6) and the bound (7).
- **Cheap to declare.** It is a form of a tool every coordinator holds, with no new tool and no new family. Its bytes are counted on charter 5's first wake against the brief's floor before it lands (`../domain/agent/room.md`, 4.3).

## 5. What wakes a task with a deferred question

- **No wake of its own.** While deferred, a question is no reason for a run (`jig/docs/design/domain/tasks/messages.md`, 6). A park leaves its task idle on its account: the leftover pass, the stuck check (6) and an escalation holder's wake on any message all skip a delivery of it already seen or deferred. A fresh, unrelated message still wakes an escalation holder, as today.
- **Its condition makes the task due.** When the answer settles, the watched task ends or the time comes, the core records the deferral met in the same commit and makes the task due as soon as it can claim, whatever the policy of the message that carried it (`jig/docs/design/domain/tasks/messages.md`, 3).
- **The met deferral is delivered exactly.** It goes to the next run as a numbered entry always offered and never cut, "Your deferral of question N is met: …", carrying the `question` reason, so its part is chosen. It stays until a fence takes it.
- **A live edge for the stuck walk.** The walk follows a deferral to what it waits for: an answer's credit to its current holder, a task to its own wakes, a time as a timer is (`jig/docs/design/domain/tasks/stuck.md`, 2 to 4).
- **Dead, it ends.** A deferral whose condition can no longer be met (5's `until` cases, or a circle closed later) ends in the commit that kills it. The question is then judged as a seen question left open (6).
- **A run in between** sees the deferred question in its waiting section, marked with its deferral, and may answer it early or defer it again.
- **The other paths keep their own jobs.** The owed-question reminder enforces the task's own question to its requester (`jig/docs/design/domain/tasks/lifecycle-endings.md`, 1), and is untouched. Nothing-awaited counts the live questions held by the task as something awaited: open, passed up to it or deferred (`jig/docs/design/domain/tasks/lifecycle.md`, 2).

## 6. A seen question left open without a word

- **The stuck check's wake becomes the reminder.** At a park, a change to the walk's graph, or a restore, a seen, open, undeferred question whose walk finds no live way forward wakes its task once in that holding, with no try spent (`jig/docs/design/domain/tasks/stuck.md`, 4 and 5). It is delivered as a numbered entry always offered and never cut, carrying the `question` reason: "Question N is still open: answer it, or defer it naming what you wait for." Several share one activation. The once is spent when a fence takes the entry.
- **With a live way forward, no reminder.** A watch, a delegate or a timer that can still bring the answer leaves the task idle, as the stuck check does today.
- **Then only the bound.** After the once, the question wakes its holder no more in that holding. Its bound passes it up (7), or anything else that wakes the task shows it again. The stuck check's tries and hold no longer apply to questions; they stay for the circles of prerequisites jig checks when they're made.
- **bounded-waits' stuck rule changes with it.** Its 5.2 has a stuck task woken at each park with its run's tries counted (`bounded-waits.md`, 5.2). Here, a stuck question gets one reminder and then its bound.

## 7. The bound is the backstop

- **Unmoved.** A deferral moves no bound. The question passes up at its bound as bounded waits made it: `waits.question` at a task and `waits.party` at a person, each capped by its asker's deadline (`bounded-waits.md`, 4.1 and 4.2; `jig/docs/design/domain/engine/waits.md`, 5). At equality the bound wins. [answered-where-asked.md](answered-where-asked.md), 5.1 revises one kind: a question its holder asked above about, linked to that question or person task, isn't passed up while the link stands.
- **Passed up, the new holder starts afresh.** The old holding's deferral becomes context: its `until` and reason are shown to the new holder, its condition is disarmed, and its suppression ends. The new holding is unseen, with no deferral and its once unspent. The new holder may defer it in turn.
- **Who answers is unchanged.** The question's first holder keeps its right to answer, beside its current holder, and the first answer settles it (`jig/docs/design/domain/tasks/messages.md`, 2). A settlement disarms every condition a deferral of it holds.
- **At the last holder** the question is overdue, as today. A deferral there still quiets its wakes. No alarm follows.

## 8. Everyone waiting sees why

- **The asker's own wait names it.** The asker's `question` or `party` wait gains an optional deferral member: its `until`, its reason and since when. Its identity and *since* are unchanged (`jig/docs/design/domain/engine/waits.md`, 2 and 4). The waits list, the asker's `task show` and its line show it: "deferred since 12:19Z: waiting for the answer to question 248962, because the user rules on the budget" (`bounded-waits.md`, 9). The client contract's member has a default, so an older client shows the wait without it.
- **The holder's side.** The holder's document lists the questions it holds, with their deferrals, as received questions apart from its own waits. Its agent `read_task` shows the same, so a coordinator reading its own task sees what it deferred.
- **No notice to the asker.** The asker's credit keeps room for its answer alone. An asker waiting needs no wake to learn that it still waits, and its views name why.
- **A relay shows the upstream deferral.** When a change's procedure has passed a producer's question up as its own question, its relay's step wait names that question's deferral as its blocker (`../domain/forge/waits.md`, 4; `../domain/forge/change/notices.md`, 2). So `change show` says what the goal waits for.

## 9. The stock charters

Narrowed by `temper/docs/design/draft/waits-and-proofs.md`, 6 and 9: no charter offers a deferral until a time, or until a task outside the holder's work.

- **The coordinator's and the goal's:** "A question you can't answer yet: defer it, with `message`'s `defer` form to its asker, naming what you wait for (the answer to the question you passed up, a task, or a time) and why. Never leave a question open without answering or deferring it." This is beside the line that has a coordinator answer a dependency's failure only once it lands (`temper/crates/temper-engine-service-stock/charters/coordinator.md`), which then defers until that task.
- **fabrig's implementer's** "Never keep a question open, or call `wait` with nothing asked, to stay alive" stays. It is about the implementer's own questions.
- **Within room.** The lines are measured on charter 5's and charter 2's first wakes against the brief's floor, with fabrig's lines over the stock, before they land (`../domain/agent/room.md`, 4.3).

## 10. Tests

Narrowed by `temper/docs/design/draft/waits-and-proofs.md`, 6: no case defers until a time; one checks that such a deferral is refused.

Focused and fuzzy suites only.

- **The two cases, reproduced red first:**
  - a coordinator that parks leaving a deferred question stays idle until the answer it named, then is made due for it;
  - one that leaves a seen question with no word and no way forward gets one reminder, and nothing more until the bound.
- **In jig's core world** (`jig/tests/core/`), where the exact offers and fences are:
  - a start list cut short, a refused offer and a committed relay, each leaving the question unseen;
  - a `defer` in the turn that first reads its question;
  - a deferral met in the same instant as the question's bound;
  - an escalation holder with a deferred question and a fresh message.
- **Each `until`:**
  - met: the answer, also after it passes up; the task's end; the time;
  - dead: the question ends unanswered, the watch ends unreadable, a circle closed later;
  - replaced by a second `defer`, with the old condition's late completion ignored;
  - refused: not open, not held here, no bound, a dead or unreadable `until`, an `at` past the bound, a circle at admission.
- **The bound and the pass-up:** a deferred question passes up at its bound; its new holder sees the old deferral as context and may defer again; either holder's answer settles it and disarms the conditions.
- **A fuzzy check in jig's worlds:** across a holding, restores included, the reminder-caused wakes of each question are at most one, and no wake is caused by a deferred question before its condition. Each `until`, met and dead, is a kind in the sweeps' reach.
- **temper's stock relay story** (`temper/tests/engine/domain/`), as two questions: the producer's question to its change, and the change's to the goal. The goal's coordinator defers the change's question until its own question to its requester is answered. The views show the deferral, and the answer reaches the producer through the relay.
- **Expectations this draft changes,** each assigned to the goal that changes the behaviour:
  - jig's tasks world's repeated parks through a hold, its two-tree circle, and its re-judging after a watch changes or after a restore (`jig/tests/tasks/tests/suite/questions.rs`), with its live-watch and timer controls kept as they are;
  - jig's core world's two tries in a row with the question part on each (`jig/tests/core/tests/suite/per_wake.rs`);
  - the stock goal story's immediate reactivation and its waiting text (`temper/tests/engine/domain/tests/suite/forge_routes/goal_questions.rs`).
  - The tests of unseen messages stay as they are, and the tests of a bound and of either holder answering gain a deferral through the handoff.

## 11. Across restarts and builds

- **Optional members, read as none, kept as droppable:** the seen fact, the reminder's once and the deferral, on a question's position and on an offer. Each has its default, so the previous build's store reads every question as unseen and undeferred (`skein/docs/design/data/codec/layouts.md`; `jig/docs/design/protocol/store/layouts.md`, 5.6). Each is marked droppable, so an older build keeping a newer store drops them and goes back to today's rules. The watch or timer a dropped deferral owned then wakes its task once, as a plain notice or timer word.
- **A restart keeps a deferral** and its condition: an answer's credit and a watch survive as they do, and a timer re-arms. A time that passed while the engine was down is met at the restart, as a timer's is.
- **The declaration** changes in one landing (4), through the host-tools contract's versions.
- **Tested both ways:** the previous layout opened by the new build, and a store holding a committed deferral reopened by the previous build's plan.

## 12. Out

- **A notice to the asker.** Its credit keeps no room for one (8).
- **Deferring proposals, escalations and words.** Proposals and escalations wait at their holder with their own stall clocks, and words are recorded, not answered. A later draft may defer them the same way, once questions show the shape works.
- **A reminder inside the run.** `wait` answering "question N is still open" before it parks would save the reminder's run (6). It crosses smith's and jig's boundary, and is left for later.
- **What `until` can name** beyond an answer, a task and a time.

## 13. Open questions

- None. The direction is the user's of 2026-11-30: a message never delivered keeps today's prompt wake, and a run declares what a seen question waits for, with the question's bound behind it as the backstop.
