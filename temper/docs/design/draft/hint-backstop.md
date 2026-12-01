# hint-backstop: what a task is told it holds is never lost

Draft, 2026-12-01, on the user's word. A task hears through its inbox what it now holds: a finding filed to it, a landing of its work. Today that news is a hint, merged per subscription, and nothing checks afterwards that the task ever heard it. On 12-01 the triager held a red for two hours without knowing, because a second finding's news replaced the first's before any run read it. This draft gives the task side the rule jig's connectors already keep for the world: hints for speed, the owner's durable record as the truth, and a backstop that reads the record when a hint goes missing (`jig/docs/design/domain/connectors-facts.md`, 1.1 and 1.2). It generalises the seen fact that `deferred-questions.md` built for questions to every message that names what it is about.

## 1. In one page

1. **Every news item and notice names its subject** (3): the thing it is about, such as a finding, a change or a branch, and says whether it is a *hint*, where the newest supersedes the rest, or an *item*, a piece of work owed to the task that matters one by one.
2. **One entry a subject** (4). Two subjects never share an entry while the inbox has room. Past that, the subscription's merged slot keeps the newest and names every other subject it stands for, so none is dropped without its name.
3. **Taken, an exact fact the owner hears** (5). An entry is taken when a committed fence of its holder's run took it, as a question is seen (`jig/docs/design/domain/tasks/deferrals.md`, 2). For an item, jig tells its owner, so the owner knows what each holder has heard and when.
4. **Settled, the owner's word** (6). The owner says when an item needs nothing more: a finding leaves `new`, or is handed on. A settled item's waiting entry leaves unread, and it wakes nothing.
5. **The owner's backstop** (7). At its holder's news pace, the owner sends again every item it sent that is neither taken nor settled. A re-sent item merges with a waiting one of its subject, so it costs nothing where the first still waits, and brings it back within one pace where it was lost.
6. **Everyone sees an item's state** (8): sent, waiting, heard by which run and when, sent again, or settled.
7. **Each sender says which kind it sends** (9): findings and a chat's work landings are items; landing steps, forge topics, watch notices, timers and amendments are hints. Words, questions and answers keep their own rules.

## 2. Where it starts

| What happened | Why it went on | Section |
|---|---|---|
| 12-01 07:47:40Z: after-landing run 106 filed red 2/174 and flake 2/175 to the triager, task 17817, in one decision. Its activity logged both arrivals; run 35136 was given 2/175's news alone, dropped it as a flake and parked. 2/174 waited two hours, until a person's message woke the triager at 09:45Z | Findings news shares one merged slot per subscription (`temper/docs/design/domain/areas.md`, 5), so 2/175's text replaced 2/174's waiting entry before any run read it (`temper/crates/temper-engine-domain/src/route/findings.rs`, its `news` helper, `each: false`) | 3, 4 |
| No wake came within the 30-minute news pace | Pacing looks only at entries still waiting (`jig/docs/design/domain/tasks/messages.md`, 3). The replaced entry was gone and the taken one was read, so nothing was left to wake on | 5, 7 |
| The triager didn't list what it held, though its stock words ask it to | Merged news is designed as "a hint to read afresh" (`jig/docs/design/domain/tasks/messages.md`, 2), and reading afresh was left to a model's run. Nothing in code checked it | 5, 7 |
| Change 28882 (12-01) sends findings news with `each`, one entry a finding while the inbox has room | A stopgap: past the room, the merged slot still replaces silently, and other senders keep merging distinct subjects, a goal's landing steps on its subscription 0 among them (`temper/crates/temper-engine-domain/src/route/forge_route/landing_route.rs`, `tell_change`) | 4, 9 |
| `deferred-questions.md` (11-30) records whether a question was seen and reminds once | Questions only: "every other message" keeps today's rules (its section 3) | 5 |

## 3. Hints and items

- **A subject** is what a message is about, named by its sender in at most 64 bytes: the resource's own name within its topic, such as a finding's `P/N`, a change's number, a branch, a head, a pull request or a commented object. jig compares subjects as bytes and reads nothing else in them.
- **A kind:**
  - *hint:* the newest says all the subject's earlier ones said, since it is a nudge to read the subject's state afresh. A branch's landings, a head's CI and a pull request's state are hints;
  - *item:* a piece of work owed to the task, each one counting until its owner settles it (6). A finding filed or handed to its holder is an item.
- **jig's own notices name theirs:** a watch's notice its target task, a timer its subscription, an amendment its task, each a hint. Their subject is their subscription already, so this changes nothing for them but the name.
- **No subject, as today:** a message an older sender sent with none reads as a hint whose subject is its subscription, merged as now.
- **Words, questions, answers, results and decisions** keep their own entries and rules (`jig/docs/design/domain/tasks/messages.md`, 2). A question's seen fact stays as `deferred-questions.md` built it.

## 4. One entry a subject

- **Admitted by its subscription and subject.** A hint replaces a waiting hint of the same subscription and subject: the newer text, the first arrival's time, and the two wake flags joined, as today's merge keeps them (`jig/docs/design/domain/tasks/messages.md`, 2). An item replaces a waiting item of the same subject the same way, since a second item about one finding, such as its labels changing, is the same work. Different subjects never replace each other.
- **Room as each has it today.** A subject's entry is admitted while the inbox has room for it as words would be. Past that, the subscription's merged slot, kept for it as now, takes the newest message and a line naming every other subject it stands for: `Also waiting: 2/175, 2/176 and 3 more`, at most 256 bytes, the count past them exact. A subject in the line is waiting, as its own entry would be.
- **Replaces `each`.** `each` becomes the hint and item kinds: a sender that sends `each` today sends items (9), and news with `each` from an older build reads as an item whose subject is its message number.
- **Ordered as now.** Entries keep their numbers and are offered oldest first (`jig/docs/design/domain/tasks/messages.md`, 6). A merged slot keeps the number of its first arrival.

## 5. Taken, a fact the owner hears

- **Taken** is `deferrals.md`'s seen fact for every entry: a committed fence of an attempt of the holder took it, by its number among the attempt's exact offers (`jig/docs/design/domain/tasks/deferrals.md`, 2). A taken merged slot takes every subject its line names with it. An entry the run was never offered, or that a fence didn't reach, isn't taken, whatever the activity log shows of its arrival.
- **The owner hears it, for items alone.** In the fence's decision, jig sends the item's connector one `Taken { task, subscription, subjects, at }` for the items that fence took, as it sends the connector other facts. A hint's taking stays inside jig, as now.
- **The owner keeps it** with the item: per holder, when it was last sent, when last taken and by which attempt. temper keeps it on the finding's row for its holder.
- **Arrival is not hearing.** The task's activity keeps logging each arrival as it does. A client that shows an item's state shows the owner's record (8), never the activity line.

## 6. Settled, the owner's word

- **The owner settles an item** for a holder when it needs nothing more from that holder: `Settle { task, subscription, subject }`. A waiting entry of it leaves the inbox unread, its name leaves a merged slot's line, and it makes the task due for nothing.
- **temper settles a finding** for its holder when the finding leaves `new` (routed, repaired, backlogged or dropped) or is handed to another holder, who gets an item of its own (`temper/docs/design/domain/findings.md`, 6; `temper/docs/design/domain/areas.md`, 5). A finding routed to a goal is a new item for that goal.
- **Settled on taking,** where the owner keeps no state for it: a chat's work landings (9) settle as their fence takes them.
- **So the owner knows every item's state:** sent, waiting, taken by which run and when, sent again, or settled. A taken item left unsettled is the holder's choice, such as a triager's queue of findings it means to group (`temper/docs/design/domain/areas.md`, 6).

## 7. The owner's backstop

- **Hints for speed, the record for truth.** As a connector keeps its working set up by reading what changed, sooner when a hint arrives, with polling as the backstop (`jig/docs/design/domain/connectors-facts.md`, 1.1), the owner keeps its holders' items up the same way: the item's news is the hint, the owner's record is the state.
- **At its holder's news pace,** the standing role's 30 minutes (`temper/docs/design/domain/agent/standing.md`, 2) or the holder's own wake policy's, the owner reads its items sent and neither taken nor settled, older than one pace, and sends each again, once a pace. A re-sent item merges with a waiting entry of its subject (4), so it adds no entry and no wake where the first still waits. Where the first was lost, by a merge, a bug or a restart, it is back within one pace.
- **Never for a taken item.** A taken, unsettled item was heard: the holder chose to leave it. Whether it earns one reminder after a long span is open (12).
- **Bounded.** One read a pace of the owner's open items, bounded by its own table's caps (`temper/docs/design/domain/findings.md`, 9), and one message a lost item. A holder that can't take room for the re-send gets it in the merged slot's line (4).
- **Across restarts:** the record is durable and the pace's alarm re-arms at start, as every engine alarm does. An item sent before a restart and not taken is sent again at the first pace after it.

## 8. What everyone sees

- **The item's state on its subject's page and reads.** `finding show` prints, for its holder: `heard by task 17817's attempt 35167 at 09:46Z`, `sent at 07:47Z, not heard yet; again at 08:17Z`, or `settled`. `finding list` marks the holder's items not heard yet.
- **A run sees what it holds.** Its brief offers its entries as now, a merged slot with its `Also waiting:` line. A run that lists its findings sees the unheard ones marked.
- **A person sees the same,** through the findings page and Home, which read the owner's record.

## 9. Which sender sends which

| Sender | Subject | Kind | Settled |
|---|---|---|---|
| a project's findings (`temper/crates/temper-engine-domain/src/route/findings.rs`, `news`) | the finding, `P/N` | item | leaves `new` or is handed on (6) |
| a goal's landing steps (`temper/crates/temper-engine-domain/src/route/forge_route/landing_route.rs`, `tell_change`) | the change | hint | |
| forge topics: a branch's landings, a head's CI, a pull request's state, comments (`temper/crates/temper-engine-domain/src/route/forge_route.rs`, `Request::News`; `temper/docs/design/domain/forge/topics.md`, 1.1) | the branch, head, pull request or object | hint | |
| a chat's work landings (`temper/crates/temper-engine-domain/src/route/copy_hearing.rs`, `each` today) | the landing | item | on taking |
| jig's watch notices, timers, amendments | target, timer, task | hint | |

A goal's landing steps today all share subscription 0, so two changes' steps replace each other. Named by change, each change's newest step waits on its own.

## 10. Across restarts and builds

- **Added members with defaults** (`skein/docs/design/data/codec/layouts.md`): a message's subject and kind, a merged slot's line, an item's sent and taken record. A store row of the build before reads as a hint whose subject is its subscription, merged as now, and a finding with no record reads as sent and not heard, so the first pace after the upgrade sends each held `new` finding once.
- **New facts both ways,** `Taken` up and `Settle` down, are members of the connector's existing messages, converted by the engine at a worker's or connector's layout as every member is. A sender at the build before sends no subject, and its news merges as today.

## 11. How it's tested

Focused and fuzzy suites only.

- **The case, red first:** two findings filed to one holder in one decision both reach its next run, in filing order, and the one the run never shows is sent again within a pace while the shown one isn't. Change 28882's test stays.
- **In jig's tasks world** (`jig/tests/tasks/`): hints of one subject replace each other and of two don't; an inbox one entry short puts the newest in the merged slot with the others named; a taken merged slot takes every subject it names; a settle drops a waiting entry unread and its name from the line; a fence that never reached an entry leaves it untaken.
- **In temper's engine domain world:** `Taken` recorded on the finding for its holder; settled on route, repair, backlog, drop and hand-off; the backstop sending only untaken, unsettled items, once a pace; `finding show` and `list` printing the state.
- **A fuzzy check in jig's worlds:** across restores and full inboxes, every item sent is taken, settled or waiting by name within one pace, and none is sent again once taken.
- **temper's stock triager story** (`temper/tests/engine/domain/`): two findings filed at once are both triaged, the second without a person's message.
- **Expectations this draft changes:** tests that count merged findings news, or a goal's landing-step news on subscription 0, each assigned to the goal that changes the behaviour.

## 12. Open questions

- **A taken item left unsettled:** whether it earns one reminder after a long span, such as a day, as a seen question earns one (`deferred-questions.md`, 6), or stays the holder's choice. The draft's default is no reminder: the triager's queue is deliberate.
- **The backstop's pace for a goal** a finding is routed to: its own wake policy's news pace, or a fixed span.
- **A person's inbox** (Needs you) as an owner of items with the same states, later.
