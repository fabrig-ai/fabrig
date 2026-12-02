# The triager acts, and its acts check themselves

Draft, 2026-11-30, from a session with the user that day. How a project's triager turns a red after landing into a repair or a question, with less of its own paperwork and more of code's checks. The user: "Ideally we'd want "routine" bug fixes that don't need judgment from to start automatically and the rest to be flagged (e.g. "this is test just broke because of a small bug or an assumption that is not true anymore, easy fix, let's repair automatically" vs "this red is surfacing a bigger unexpected issue, let's ask")"; and, of how: "If we make sure the triager has evertyhing he needs upfront (the failure, the classes) he would then "just do it" (i.e. it would ask code to either schedule the repair or escalate), the code still doesn't blindly accept those actions, it checks them mechanically and possibly return an error when something is wrong, and in that case yes, the agent should correct himself." It revises [../domain/red-repairs.md](../domain/red-repairs.md), [../domain/areas.md](../domain/areas.md) and the triager's charter, as section 9 says, and wins where they differ until its plan folds it in. Its plan is [triager-acts.execution.md](triager-acts.execution.md).

## 1. In one page

- **The triager judges, code checks** (section 2): it sorts each red (routine, a decision, a flake, blamed wrongly), and for each it calls one act. Whether that act may happen without its person is code's, inside the act.
- **Everything upfront** (section 3): a red finding, as its holder reads it, says what `repair` would do with it now: decided or asked, its attempts, the live repair goals against the cap, and what the triager's funds leave.
- **`repair`, for a routine red** (4.1): code judges the project's routine-repair class. Where agents decide, it makes the goal and writes the decision under Decided for you; where the person is asked, it refuses, saying to escalate.
- **`escalate`, for the rest** (4.2): code makes the person task, addressed to the culprit goal's person or the triager's own, in the form Needs you draws as a group, and holds the findings while it is open. The answer comes back to the triager, which carries it out: a repair the person chose is `repair` with `answered`, checked against that answer.
- **A refusal says what to do** (section 5), and the triager does it: escalate, wait for a repair goal's end, or move the blame first.
- **The routine-repair item is named, not numbered** (4.1): the stock classes' item for it carries the act it governs, `repair`, so no agent looks an item's number up.
- **`decided` stays** for choices with no act of their own; a repair no longer needs one.

## 2. Today

- **The triager sorts** (`../domain/red-repairs.md`, section 2) and, before a routine repair, calls `decided` with kind `findings` and `under` the classes item whose words are "a repair goal for a routine red after landing", item 8 of the stock's tables (`../domain/forge/attention.md`, section 6). On Decided it calls `repair`; on Ask it asks its person, with a person task it builds (`../domain/areas.md`, section 6).
- **`repair` doesn't read the class** (`../domain/red-repairs.md`, 4.2): it refuses past the attempts, the live repair goals, the triager's funds and the project's settings, never for a missing or ignored `decided`. The rule that a routine repair may start alone lives in the charter's words alone.
- **What goes wrong:** the item's number is nowhere on the triager's path. Its finding reads don't show the classes, `decided`'s Ask doesn't say which item would have decided, and the charter says only "an item with words in the project's classes". On dev.fabrig.ai the triager concluded no classes were configured, called `decided` without `under`, and asked its person about every red, routine ones included (2026-11-30).

## 3. What the triager reads

A red finding filed under `wait: landed` (`../domain/red-findings.md`, section 4), as `finding show` and the `finding` tool's `show` give it to its holder, gains a block of lines after its body, computed for the caller as it is read:

```
Repair: agents decide, then tell you (routine repairs)
Attempts: 1 of 2; the last, goal G, still failed 3 of its tests
Repair goals live: 1 of 2 (goal H)
Funds: the triager's period leaves 9,200,000,000.00, a repair takes 4,000,000,000.00
```

- **`Repair:`** what `repair` of this finding alone, by this caller, would meet now, by the act's own checks (4.1; `../domain/red-repairs.md`, 4.2), in order: `off`, with why, where the project's repairs are off; `ask first`, past its attempts or after a cancel; `in escalation E`, while one is open; else the class, judged for the caller's person, their Away and the caller's `Asks: always` at the read, in Decided for you's words, `agents decide, then tell you`, `asks you, unless you're away` or `asks you, even when away`.
- **`Attempts:`, `Repair goals live:`, `Funds:`** the counts `repair` checks, so the triager sees a refusal coming.
- **Shown to the holder alone,** on `show`: `finding list` gains nothing, since its rows may have several holders.
- **Nothing here is stored:** each line is read at the read, so a change of the classes, the repairs or the period shows at the next.

## 4. Its acts

### 4.1 `repair`, a routine red

- **Its form stays** (`../domain/red-repairs.md`, 4.1): one to 16 findings of one repository and the triager's words, with one new, optional parameter, `answered`, below.
- **Judged in the act:** in the act's decision, before 4.2's other checks of that document, the root judges the project's classes (kind 8, or its stock, the source `decided` takes for a standing role) for kind `findings`, `under` the routine-repair item, no paths, for the person `decided` would have found, with their Away at the decision's wall and the caller's `Asks: always` (`../domain/forge/attention.md`, sections 5 and 6).
  - *Decided:* the goal is made as today, and in the same decision a Decided-for-you row is written: its question "Start a repair goal for findings P/N, P/M?", its options "A repair goal" and "Ask you", `took` the first, its `why` the act's words' first line cut to 400 bytes, and the goal's number, a field the row gains. Room for the row is checked first: where the project's rows leave none (`forge.decided_per_project`), the act is refused as asked, below, and nothing is made.
  - *Asked:* refused, `routine repairs ask in project P: escalate findings P/N, P/M` (section 5), nothing made and no row written.
- **The routine-repair item:** the classes' item of subject `findings` whose `act` is `repair`. An item gains an optional `act` (section 8), at most one item an act; the stock tables' eighth item carries `act = "repair"` beside its words. A table of the project's own with no item so marked judges `findings`' own item, as `decided` judges a call naming no `under` today: its repairs are decided where its owners set starting work on findings at Decide, and asked otherwise. Whether repairs run at all stays kind 4's `repairs` (`../domain/red-repairs.md`, section 7).
- **`answered`, a person's answer:** the number of an escalation (4.2) that named a repair choice and whose answer took it, made by the caller, holding every finding of this call, each still the caller's and uncleared. The class isn't judged, and neither are `repair_attempts`, the cancel's refusal or `repair_goals`, since the person decided: such a goal counts in no cap, as a goal started on an answer does today (`../domain/red-repairs.md`, section 6). Repairs off, the funds and what jig refuses still refuse it. An escalation authorizes one repair: the act consumes it in its decision, and a second `answered` naming it is refused.
- **Overturned:** a repair's row is overturned as any row is (`../domain/forge/attention.md`, section 5), and the client's message to the triager names the row's goal. The triager cancels it where it is live, and its findings come back as a cancelled goal's do (`../domain/red-repairs.md`, 5.3), so their next `repair` is refused and the triager escalates; a goal already ended is said so, and its judging stands.

### 4.2 `escalate`, the rest

- **An act of the `finding` tool, and `temper ctl finding escalate`,** by the findings' holder: one to 16 findings, each `new` and the caller's; a question of one sentence, 1 to 400 bytes; two to six choices, each 1 to 120 bytes, the recommended first; optional context, 1 to 4,096 bytes; the group's noun and phrase; optionally `repair`, the choice that starts a repair; and `because`, `class` after a class's refusal, or `decision` for the triager's own sort. Each line is one line, and every bound is the line form's (`../domain/agent/agents.md`, section 2).
- **Code makes the person task** as `need ask` makes one (`../client/ctl/tools-acts.md`, section 1): the question, the context, then the trailing `Choice:`, `Findings:` and `Group:` lines, in the order `question::parse` reads them (`../domain/agent/agents.md`, section 2), so Needs you draws it as a group's card (`../domain/areas.md`, section 6). With `because = "class"`, the act judges the class again and writes the asked row `decided` would have, so the card says why it reached the person and offers Stop asking; it is refused where the class now decides, saying to repair. With `decision`, no row, and it reaches as any question.
- **Its person,** as `../domain/red-repairs.md`, section 2 says today: the culprit goal's person, `Person N` of the findings' blame, where every finding names the same one; otherwise, or where that delegate is refused, the triager's own person.
- **Held while open:** the escalation records its findings, and each finding its open escalation (section 8), in the act's decision. While it is open, its findings are refused another escalation, `repair` without `answered`, `route`, `backlog`, `drop` and `blame` to their holder, each naming it; the triager withdraws it first, by cancelling its person task, which clears the links. A finding that leaves the holder meanwhile, handed by an owner or re-owned by an area's change, or cleared by a run, leaves the escalation in the same decision, and the answer says which left and why.
- **The answer** reaches the triager as its delegate's result, as a person task's does today, with the findings still held. It carries it out: `repair` with `answered`, or `backlog`, `drop` or `hand`. An answer to a cancelled escalation is no answer, as for any cancelled task. The links clear as it ends.

### 4.3 The others

- **`drop`, `backlog`, `hand`, `route` and `blame`** stay as they are (`../domain/findings.md`, section 6; `../domain/red-repairs.md`, section 3), with no class judged, since none starts work, beside the refusals of 4.2 while an escalation is open. A flake is dropped, saying so; a blame moved before any repair, as the charter says today.

## 5. What code checks, and what the triager does with a refusal

Every refusal names what failed and what to do instead, in the act's answer, and the triager's charter says to do it:

| Refusal | The triager then |
|---|---|
| `routine repairs ask in project P: escalate findings P/N, P/M` | escalates them, with the repair it recommends first |
| `ask before repairing finding P/N again` (`../domain/red-repairs.md`, 4.2) | escalates it |
| `project P has its K repair goals live: goal G, goal H` | waits for one to end; it is woken by that goal's result |
| `the triager's period has L left, short of the repair goal's budget B` | escalates, since money waits for its person |
| `finding P/N is in escalation E, still open` | waits for E's answer, or withdraws E first |
| `escalation E authorizes no repair of finding P/N` | carries E's answer out as its words say |
| any other of `../domain/red-repairs.md`, 4.2 | as that section's words say |

A refused act changes nothing, so a retry after a correction is a new act.

## 6. What reaches the person

- **A routine repair** shows under Decided for you, with the act's first line as why and its goal, and can be overturned (4.1).
- **Everything else** is a question in Needs you: the escalation, a group's card with its choices and the triager's pick first, saying why it came where a class asked.
- **No act reaches the person twice:** an open escalation holds its findings (4.2), and a repair made shows once.

## 7. The triager's words

The stock's charter 14 (`../../../crates/temper-engine-service-stock/src/stock/triager.md`) says the sorts in fewer words: routine, a bug with a clear repair within what the culprit was asked to do, such as a small bug or an assumption that no longer holds, calls `repair`; a product decision, or a bigger issue the red surfaces, calls `escalate`; a flake is dropped; blame is moved first where it's wrong. It drops the `decided` step before a repair and the person task it built by hand, and adds "on a refusal, do what its words say". A project that wants other sorts writes its own words for the triager in `.temper/charters/triager.md` ([archive/temper-dir-settings.md](archive/temper-dir-settings.md), 4.4).

## 8. Upgrades

- **New stored values,** each a field appended by the upgrades rule (`../protocol/wires.md`, section 6; jig's `protocol/store/layouts.md`), read as absent from a value written before it: a classes item's optional `act`, in the classes' store family and on the client wire; a Decided-for-you row's goal; an escalation's findings and its repair choice, on its person task's record; a finding's open escalation.
- **The stock's classes** gain `act` on their eighth item: a project with no classes of its own takes it at the next start; a project whose kind 8 holds a table of its own keeps it as written, judged as 4.1 says, until its owners mark an item.
- **Calls across the upgrade:** host tool calls are named and decided once (`../domain/agent/tools.md`), so a `repair` decided before it replays its answer, and one undecided is judged by these rules. An older worker's agent, whose tools lack `escalate` and `answered`, is refused by name and waits for a worker that has them (`../protocol/wires.md`, sections 5 and 7).
- **Clients:** the finding's read block, `finding escalate` and `--answered` are new on the client wire; a client at the older layout is refused by name and reloads or upgrades (`../protocol/wires.md`, section 9).
- **Nothing else moves:** kind 4's `repairs`, the caps, the deadline and the tiers are as they are.

## 9. What it changes elsewhere

| Document | Its sections | The change |
|---|---|---|
| [../domain/red-repairs.md](../domain/red-repairs.md) | 1, 2 | the triager calls `repair` or `escalate`; the act judges the class |
| | 4.1, 4.2 | `answered`; the class's refusal first; the escalation's refusals |
| | 6 | a person's answer is `repair` with `answered` |
| | 9 | the stock's eighth item carries `act = "repair"` |
| [../domain/areas.md](../domain/areas.md) | 6, 7 | `escalate` in the acts' table; the triager's groups asked by it |
| [../domain/forge/attention.md](../domain/forge/attention.md) | 5, 6 | a repair's row written by the act, with its goal; an item's `act` |
| [../domain/red-findings.md](../domain/red-findings.md) | 4 | the read block of section 3 |
| [../client/ctl/findings.md](../client/ctl/findings.md) | its acts | `finding escalate`, `finding repair --answered` |
| charter 14's words | its sorts | section 7 |

## 10. Open questions

None.

## 11. Later

- **Other acts judged in place:** a standing role's `goal` or `change` judged by the project's classes for their kinds, as `repair` is here, where `decided` is a separate call today.
- **The triager's sorts as data:** a red's sort recorded on the finding, so a person reads why it was routine or asked.
