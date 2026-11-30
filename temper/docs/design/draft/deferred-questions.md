# deferred-questions: a task says why it can't answer yet, and waits for that

Draft, 2026-11-30, on the user's word. A question a task saw and can't answer yet wakes it again every time it parks, with nothing new to act on. This draft lets the run defer the question, naming what it waits for and why. temper watches that, wakes the task when it happens, and shows the deferral to everyone waiting on the answer. The question's own bound stays behind it as the backstop. Its reasons are in [deferred-questions.notes.md](deferred-questions.notes.md).

## 1. In one page

A delegate asks its coordinator a question the coordinator can't answer yet: it has passed it up and waits for the answer, or it waits for a task, or for a person. The coordinator parks. jig judges the open question again as the run ends and makes the task due at once. The next run finds nothing new and parks again. On dev.fabrig.ai, two coordinators did this three times in a row in two days. Nothing ended it but other words arriving.

1. **Seen and unseen** (3). A message the run never saw (it arrived too late, or was held back, refused at the run's entrance or left past its fence) wakes the task again at once, as today: it was never delivered. A question the run saw and left open is different. temper knows which it showed the run.
2. **A question can be deferred** (4). A run that can't answer a question yet says so with `message`'s `defer` form: the question, what it waits for and why. It can wait for the answer to a question the task asked, a task's end, or a time.
3. **The deferral wakes the task, not the question** (5). While deferred, the question makes no wake of its own, and the stuck walk follows what it waits for. When that happens, the task wakes and the deferral ends, the question first in front of the next run. A deferral that can no longer be met ends at once, and the question is judged again.
4. **A question left open without a word wakes the task once** (6), as words left unrecorded do today, with a reminder to answer or defer it. After that, only its bound moves it.
5. **The bound is the backstop** (7). A deferral moves no bound: the question still passes up at its `question` or `party` bound, as bounded waits made it.
6. **Everyone waiting sees why** (8). The asker gets a notice, its wait names the deferral, and the waits views show "deferred: waiting for …, because …".
7. **The stock charters ask for it** (9), and a fuzzy check pins that no task is woken twice by a question it saw (10).

It replaces the pause messages.md 3 plans for a park that wakes at once (`jig/docs/design/domain/tasks/messages.md`, 3), which was never built.

## 2. Where it starts

| What happened | Why it went on | Section |
|---|---|---|
| Coordinator 21405 (11-29) left delegate 24170's question 248985 open while it waited for the user's ruling on a budget. Three runs in a row were woken by the same question within a tenth of a second of parking. Each read its brief, found nothing new and parked, at a cost of 228, 787 and 1,194. | An open question is among every run's reasons, and one left open by a run that parks idle wakes the task again (`jig/docs/design/domain/tasks/messages.md`, 2, *Open questions stay in front of it*). The stuck check makes the task due on it, spending a try, wherever the walk finds no way forward (`jig/docs/design/domain/tasks/stuck.md`, 4 and 5) | 5, 6 |
| Coordinator 25060 (11-30) did the same with question 251516, which it had passed up | The question it passed up is a new question of its own. Nothing ties the two, so the walk can't see that the first waits on the second | 4, 5 |
| A scan of the last 30 goals' trees on 2026-11-30: 12 of 296 tasks were woken again at once by the same message after parking | The planned pause (`jig/docs/design/domain/tasks/messages.md`, 3, *A park that wakes at once waits a pause first*) was left out of the 11-19 merge and never built | 1 |
| Goal 23437 (11-29) waited three hours on a question its requester had answered, and its milestone heard nothing | A run read the answer mid-run and wrote its report as still waiting. Nothing showed the asker what the question was waiting on | 8 |

## 3. Seen and unseen

- **Unseen, it wakes as today.** A message is unseen by a run when the run's attempt never had it among its exact offers, or had it and never took it: it arrived after the attempt's last fence, a part or a pace kept it back (`jig/docs/design/domain/tasks/messages.md`, 6), smith's entrance refused it, or the run's last fence came before it (`jig/docs/design/domain/tasks/messages.md`, 2, *Refused or unread, a message stays*). It is judged again when the run ends, as if it arrived then. The next run is offered it, so this converges in one run.
- **Seen, a question is the run's to settle.** A question asked of the task is **seen** by an attempt that was offered it, by its number, at its start or by a relay, and committed a fence past it. Its brief's waiting section rendering it counts only where the start carried it whole (`jig/docs/design/domain/engine/briefs.md`, 1.2). The kind of message the run's parts covered never counts as seeing it.
- **Kept per question, not per kind.** The core keeps, on the question's position at the task that holds it (its first holder, or the holder it passed up to), the attempt that last saw it. It is an optional member, and the previous build's positions read as unseen (11).
- **Words keep their own rule.** Unrecorded words wake the task once, and a run records them with `mark_read` or a note (`jig/docs/design/domain/tasks/messages.md`, 2, *Words that direct it stay until a run records them*). Proposals and escalations an agent holds keep theirs (`jig/docs/design/domain/tasks/proposals.md`). This draft defers questions alone (12).

## 4. Deferring a question

- **The act:** `message` gains a fourth form, `defer`, beside `words`, `question` and `answer` (`jig/docs/design/domain/engine/executors-tools.md`, 1). It names the question by number, what it waits for (`until`) and why (`why`, at most 256 bytes, plain words for a person). It sends nothing new to the asker but the notice (8). It is admitted only for a question asked of this task, or passed up to it, that is open and seen by this run.
- **What it can wait for,** each checked live as the act is admitted, and refused with words naming why otherwise:
  - `{"answer": Q}`: the answer to question Q this task asked, still open. This is the coordinator's case: it passed the question up, or asked its own requester.
  - `{"task": T}`: task T's end, a task the run may read and subscribe to, as a watch is admitted (`jig/docs/design/domain/tasks/messages.md`, 4). A delegate's result, a person task's answer and a change landing are all a task's end.
  - `{"at": TIME}`: an instant, at most the question's bound (7).
- **One deferral a question.** A later `defer` of the same question replaces the earlier one, with a fresh *since*. An answer ends it, and so does the question's end.
- **Kept with the question.** The deferral, with its `until`, its `why`, its *since* and the attempt that made it, is kept on the question's position beside the seen attempt (3). The previous build's positions read as having none (11).
- **Cheap to declare.** It is one more form of a tool every coordinator holds, with no new tool and no new family. Its declaration's few bytes are counted on charter 5's first wake against the brief's floor (`../domain/agent/room.md`, 4.3) before it lands.

## 5. What wakes a task with a deferred question

- **No wake of its own.** While deferred, a question is no reason for a run (`jig/docs/design/domain/tasks/messages.md`, 6). A park leaves its task idle on its account, and the stuck check, the owed-question reminder and the leftover pass all skip it (`jig/docs/design/domain/tasks/stuck.md`, 4).
- **What it waits for wakes it.** The answer, the task's end or the time arrives as the message it already is: an answer, a watch's notice, a timer word. That message wakes the task by its own kind, the deferral ends, and the question goes first in the next run's waiting section, marked "your deferral of it was met: …".
- **A live edge for the stuck walk.** The walk follows a deferral to what it waits for: an answer's credit to its holder, a task to its own wakes, a time as a timer is. A circle through a deferral is caught as any circle is (`jig/docs/design/domain/tasks/stuck.md`, 4).
- **Met or dead, it ends.** It ends when what it waits for comes, and when that can no longer come: question Q ends unanswered, task T is lost to the run's reads, or the time is past at a restart. Ending dead, the question is judged again at once, as a seen question left open (6).
- **A run in between sees it.** A run woken by anything else shows the deferred question in its waiting section with its deferral, so it can answer early or defer again.

## 6. A seen question left open without a word

- **One wake, with a reminder.** A run that parks leaving a seen question neither answered nor deferred wakes its task once more, on that question. The next run's waiting section says: "Question N is still open: answer it, or defer it naming what you wait for." This is the rule words left unrecorded already have (`jig/docs/design/domain/tasks/messages.md`, 2). The once is kept per question on its position, cleared by a deferral or an answer.
- **Then only its bound.** A second such park makes no wake. The question waits for its bound (7) or for anything else that wakes the task.
- **The stuck check keeps its job** for real circles: a seen question whose task has no live way forward, deferral or watch, is stuck as today (`jig/docs/design/domain/tasks/stuck.md`, 4 and 5). Its tries are spent on reminder wakes, not on a wake at every park.

## 7. The bound is the backstop

- **Unmoved.** A deferral moves no bound. The question passes up at its bound as bounded waits made it: `waits.question` at a task and `waits.party` at a person, each capped by its asker's deadline (`bounded-waits.md`, 4.1 and 4.2; `jig/docs/design/domain/engine/waits.md`, 5). Passed up, it carries its deferral, which the new holder sees and may answer over.
- **An `at` past the bound is refused,** naming the bound. A task that needs longer asks its own requester, as its charter says.
- **At the last holder** it is overdue, as today, deferral and all.

## 8. Everyone waiting sees why

- **The asker hears once.** A `defer` sends the asker a notice: "Question N is deferred: waiting for X, because Y." It goes in the room kept for the question's notice (`jig/docs/design/domain/tasks/messages.md`, 2, *room kept*), merged with one still waiting, and wakes the asker by its notice policy. A relay that asked on another's behalf passes it on downstream as it passes answers (`../domain/forge/change/questions.md`, 1, *Its questions*).
- **In the views.** The asker's `question` or `party` wait, the holder's `task show` and the project's waits list name the deferral beside the wait: "deferred since 12:19Z: waiting for the answer to question 248962, because the user rules on the budget" (`jig/docs/design/domain/engine/waits.md`, 2 and 8; `bounded-waits.md`, 9). The deferral is a member of the wait, not a new kind, so the closed set of kinds stays as it is.
- **In `read_task`.** An agent reading the asker's or the holder's task sees the same line, so a coordinator never needs to message a delegate to say it's still waiting.

## 9. The stock charters

- **The coordinator's and the goal's:** "A question you can't answer yet: defer it with `message`'s `defer` form, naming what you wait for (the answer to the question you passed up, a task, or a time) and why. Never leave a question open without answering or deferring it." This replaces the lines that tell a coordinator to answer only once a dependency lands, which says nothing to the asker meanwhile (`temper/crates/temper-engine-service-stock/charters/coordinator.md`).
- **fabrig's implementer's** "Never keep a question open, or call `wait` with nothing asked, to stay alive" stays. It is about the implementer's own questions.
- **Within room.** The lines are measured on charter 5's and charter 2's first wakes against the brief's floor, fabrig's lines over the stock, before they land (`../domain/agent/room.md`, 4.3).

## 10. Tests

Focused and fuzzy suites only.

- **The two cases, reproduced red first:**
  - a coordinator that parks leaving a seen, deferred question stays idle until the answer it named arrives;
  - one that leaves a seen question with no word is woken once, with the reminder, and not again.
- **Unseen stays prompt:** a question a part kept back, one past the run's fence, and one smith's entrance refused each wake the next run at once, and that run is offered it.
- **Each `until`:** met (the answer, the task's end, the time), dead (the question ends unanswered, the task becomes unreadable, the time passes at a restart), and replaced by a second `defer`. Refusals: an unseen question, one not asked of this task, a dead or unreadable `until`, an `at` past the bound.
- **The bound wins:** a deferred question passes up at its bound with its deferral, and the new holder's answer ends both.
- **Seen by another:** a question deferred by one run and answered by a later run woken by something else.
- **A fuzzy check in jig's tasks world** (`jig/tests/tasks/`): at each quiet point, no task was made due twice in a row by the same question it saw, nor once by one it deferred. Kinds for each `until`, met and dead, are counted in its sweep's reach.
- **temper's stock relay story** (`temper/tests/engine/domain/`): a change's question passed up to the goal's requester and deferred by the coordinator; the asker's notice, the deferral in `waits --project`, and the answer reaching the producer.
- **The tests that pin today's prompt wake of a seen question change with this draft:** the tasks world's read-question wake and the stock goal's relay story. Each is listed in its goal's spec, with its new expectation. Tests of unseen messages stay as they are.

## 11. Across restarts and builds

- **Optional members, read as none:** the seen attempt, the reminder's once and the deferral on a question's position, each with its default, so the previous build's store reads every question as unseen and undeferred. It is judged as today until a run of the new build sees it (`skein/docs/design/data/codec/layouts.md`; `jig/docs/design/protocol/store/layouts.md`).
- **A restart keeps a deferral** and re-arms what it waits for: an answer's credit and a watch survive as they do, and an `at` re-arms its timer. One whose time passed while the engine was down ends dead at the restart (5).
- **The `defer` form is new in the host tools' declarations.** A run of the previous build never sees it, and its parks keep today's rule. The upgrade's adapters carry the declaration both ways, as every changed declaration is carried (`../domain/agent/declarations.md`, 4).
- **The notice is a notice,** a kind every build knows, so an asker on the previous build reads it as words.

## 12. Out

- **Deferring proposals, escalations and words.** Proposals and escalations wait at their holder with their own stall clocks, and words are recorded, not answered. A later draft may defer them the same way, once questions show the shape works.
- **A reminder inside the run.** `wait` answering "question N is still open" before it parks would save the reminder's run (6). It crosses smith's and jig's boundary, and is left for later.
- **What `until` can name** beyond an answer, a task and a time, such as a change landing on main or a person's words. Each is a task's end already, or words, for now.

## 13. Open questions

- None. The direction is the user's of 2026-11-30: unseen messages retry at once, and a run declares what a seen question waits for, with the question's bound behind it as the backstop.
