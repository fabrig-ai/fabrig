# Gatherings

Provisional, 2026-11-16, revised 2026-11-29 for a gathering ended by
its closer (`temper/docs/design/draft/ways-recipes.md`, 3), and
2026-12-13 for its requester task steering its delegates (section 6). A gathering is a task that holds the delegates
parties make beneath it, and ends on its requester's word once they have
ended: the primitive under an application's set of goals, such as
temper's milestone (`temper/docs/design/draft/milestones.md`, section
7). It is a core procedure (`README.md`, section 5) that does nothing
but wait. Parties make its delegates with `Delegate` (`README.md`,
section 4), and its requester ends it with `Conclude` (section 3).

## 1. In one page

- **A core procedure, never stepped.** Its executor is the core's, so no
  connector steps it and nothing it hears runs anything (section 4).
- **Made by a party, who ends it.** A party's `Create` makes it, as a
  root, with `ended_by: Requester` (`lifecycle-endings.md`, section 2), or
  with a closer (section 3), and a report for its contract
  (`gatherings.md`, section 2); or a party's `Delegate` carrying recipes
  makes it beneath a task, a work started there (`recipes.md`, 3),
  requested by that task and funded by the party.
- **Filled by parties.** A party who may act on it makes its delegates
  with `Delegate`, funded from its budget, within its delegation and its
  deadline, as if it had made them itself (`README.md`, section 4;
  `../authority-checks.md`, 1.4).
- **Concluded by its requester's word.** `Conclude` says no delegate
  joins it any more. It ends done once that is said and every delegate
  it has has ended, with a report counting their endings (section 3).
- **Or closed by its closer.** One made with a closer has its closer
  made at that point instead, and ends with the closer's result: the
  application's mechanical work on what the gathering holds, such as
  temper's landing of a milestone's branch
  (`temper/docs/design/domain/milestones.md`, section 12), done before
  it ends (section 3).
- **Steered by its requester task.** Where its requester is a task,
  that task reaches its live delegates as its own, one level down,
  within its authority and the gathering's (section 6).
- **Everything else is a task's:** its tree, its budget and spend, a
  placed hold over its subtree, a cancel of its tree, its document and
  its delegates' reads.

## 2. A gathering

- **Its executor:** `Procedure { connector: RECURRING, code: GATHERING }`:
  the core's reserved connector number (`RECURRING`, `u16::MAX`, in
  `jig-domain-core-vocabulary`) and code `GATHERING`, 2, beside the
  recurring procedure's 1. The deployment always has it, and a party's
  role's delegation names it among the executors they may create with,
  as any procedure (`../authority.md`, section 3).
- **Its shape,** checked with every batch's checks (`README.md`, section
  4), whoever makes it, each refused as a task its executor cannot take
  is:
  - *its requester a party:* a party's `Create`, or an accepted proposal
    whose tasks are its accepter's; *or a task,* where the gathering is
    a work started beneath it (`recipes.md`, 3), a party's `Delegate`
    carrying recipes, which the party funds. A run's delegation, any
    other task's batch, and a `Delegate` carrying none, whose tasks a
    task requests and funds, make none;
  - *`ended_by: Requester`,* since nothing else would end it, *or
    `Closer { connector, code }`* (`lifecycle-endings.md`, 3), its
    requester's word still the one that ends it and its closer the
    application's work once that is said (section 3); its making is
    refused, beyond authority, where its own delegation does not name
    the closer's procedure, as an agent task's is. A gathering with any
    other ending is refused as a misplaced ending is (`EndedBy`), and
    `Requester` stays refused on every other procedure;
  - *a report* for its contract;
  - *no conversation* (an agent's alone), and *no question owed*: its
    spec's `asks` false;
  - *no dependencies:* a batch naming one for it, and an amendment
    adding one, are refused. It waits on nothing, so it is active from
    the commit that makes it, and never kept (`lifecycle-endings.md`, 1).
- **Its template,** where an application offers one: a template whose
  executor is chosen, whose ending is `Requester` and which is no
  conversation is a gathering's.
  The configuration checks its flags as a gathering's
  (`../../protocol/configuration-templates.md`, 1), and its creator fills the
  gathering's executor, as temper's milestone template does
  (`temper/docs/design/domain/milestones.md`, section 2). A
  configuration template that is a gathering's ends by `Requester`, as
  ever; a closer comes from a batch or a recipe's template that names
  the gathering's executor itself (`recipes.md`), as temper's resolution
  of a way's gathering holding a branch does
  (`temper/docs/design/domain/ways/README.md`, 4).
- **The rest is any task's:** its words (what it is for), parameters
  none, tracked and priority, label, listed and retention, budget,
  deadline and authority. Its authority bounds its delegates, as any
  task's bounds those it makes: its delegation's kinds, tasks and depth,
  its budget, its deadline (`../authority-checks.md`, 1.1).

## 3. Concluding

- **`Conclude`** names a gathering: its requester's word that no delegate
  joins it any more (`../people/acts.md`, 1), or, where its requester is
  a task, the word of a party in whose tree it is. It needs the task in
  the party's tree, or maintainer; a live gathering. An ended one is refused
  *ended*; a task that is not a gathering *not well formed* (`EndedBy`).
- **Kept for good:** the task's record keeps
  `concluded: Option<Concluded>`, `Concluded { by: u64, at: Wall }`: the
  person who said it and the wall time of the decision. Nothing clears
  it. A second `Conclude` is answered done and changes nothing: the
  first is kept. Its history keeps the line, as an amendment's.
- **No party's delegate joins it once concluded.** A party's batch
  beneath a concluded gathering is refused `Concluded { at }`, naming
  when, in the tasks child and to the party (*concluded*,
  `../../client/domain/contract/answers.md`, section 1). The
  application's own are not: its closer's, and a batch the
  application's root makes beneath it in a decision of its own, with no
  party as its maker, as temper makes a catch-up into a milestone's
  branch (`temper/docs/design/domain/forge/updates.md`, 1). A
  concluded gathering takes no new work, while what the application
  does on what it holds goes on until it ends.
- **It ends** in the decision where the last of these comes to hold: it
  is concluded; no delegate of it lives; it is active, not held. So at
  `Conclude` itself when it has no live delegate; when its last live
  delegate ends; or when a release lifts its last hold. Ended by
  `Requester`, it ends done, closing as a procedure's result closes it
  (`lifecycle.md`, 1 and 7), with a report whose words are exactly
  `Concluded: D done, F failed, C cancelled.`, the counts of its direct
  delegates' endings its record keeps (`README.md`, section 3), in
  decimal, all three always.
- **Ended by a closer,** it makes its closer in that decision instead,
  as an agent task's is made where its notice would be
  (`lifecycle-endings.md`, 3, *Made where the notice would be*): one
  procedure task, its own delegate, the closer's procedure, with jig's
  fixed words, the gathering's contract, its authority whole one level
  shallower, and its budget `AsAllowed` within the gathering's. A
  refused making holds it, its words naming the refusal. It stays active
  meanwhile, keeping the closer's number; a batch the root makes beneath
  it while its closer lives is the closer's dependency
  (`lifecycle-endings.md`, 3, *New work keeps it waiting*). The closer's
  success ends it done with the closer's result, checked against its
  contract (`lifecycle-endings.md`, 3, *Its success ends the task*).
- **What it counts** is what joined it: the counts of its delegates'
  endings, in its words, on its record and on its task line, and its
  delegates live, are of those a party made beneath it. The
  application's own, its closer and the root's batches, are its
  delegates in every other respect (its tree, its funds, its ending's
  wait) and counted in none of these, so a milestone's goals are
  counted whatever its catch-ups.
- **A closer that ends otherwise,** failed or cancelled, holds it: a
  gathering has no run to judge it, so its requester does. The hold's
  words name the closer and how it ended, and the hold reaches its
  requester as any root's does (`proposals.md`). A release makes its
  closer again in the decision that lifts the hold; a cancel ends it
  cancelled.
- **Otherwise it ends as any task:** a `Cancel` closes it and its tree,
  concluded or not, and it ends cancelled. A placed hold over it holds
  it, and its delegates' failures hold nothing of it, since it depends
  on none of them.
- **Its delegates move neither in nor out.** A move (`changes.md`) into
  or out of a gathering is refused, when moves are built: a delegate
  joins it at its making alone.

## 4. What it never does

- **It is never stepped.** As the recurring procedure, it is never due
  for a connector's step: no step is asked for it, at its activation or
  on anything it hears.
- **It keeps no delegate's result.** Each result reaching its inbox is
  taken as it arrives, so the delegates it has over its life are bounded
  by its delegates live at once, never by its inbox (`messages.md`, 2).
  The results stay in the store, and its record counts their endings.
- **It reads nothing:** the core declares that it takes neither words
  nor questions (`messages.md`, 5, *Who reads, by its executor*), so
  what a task sends it passes up, by the rule every task that reads
  none of a kind follows (`messages.md`, 5): to its requesting person,
  as an entry of their inbox (`../people/README.md`, section 5), held
  at the gathering within its inbox's bounds; under a deployment's
  gathering, refused at its sender's entrance, `Unread`. A party's
  words to it are not offered (`../people/acts.md`, 1).
- **It decides nothing,** as no procedure does (`proposals.md`): its
  delegates' proposals and escalations pass it to its requester.
- **It answers no question,** as that rule has it: a question a
  delegate asks its requester, the gathering, in the question form, is
  held at the gathering for its requesting person, an entry of their
  inbox as a question from the delegate, waiting until they answer it,
  as a conversation's question to its person waits. Where the
  gathering's requester is another task, the question passes to the
  first reader above it (`messages.md`, 5). Where that reader is a
  conversation and the application offers direct answers to its person,
  the question waits with the conversation for that person. The answer
  reaches the delegate as its requester's answer, in the answer form,
  and the gathering's inbox holds neither the question nor its answer.
  The gathering's own answer is refused. Under a deployment's
  gathering the question is refused at the delegate's entrance, since
  nothing above reads it.
- **It spends nothing of its own.** It has no run; what it spends is its
  delegates' (`../authority-budgets.md`, section 1).

## 5. Reads

- **Its document** carries `concluded`, or none while delegates may join
  (`../../client/domain/contract/documents.md`, 1).
- **Its delegates,** live and ended, are read as any task's: its live
  subtree, and the ended delegates' index (`../../protocol/store/keys.md`,
  1.4).

## 6. Steered by its requester task

A gathering runs nothing, so where its requester is a task, that task
steers the gathering's delegates as it steers its own, one level down:
temper's chat steers the goals of the milestone its offer started
(`temper/docs/design/domain/milestones.md`, section 5). Written from
the user's request of 2026-12-13, after a chat whose milestone's goals
had all started at once could neither send them words, introduce them,
nor defer their questions until one another's ends, and its person
added their dependencies by hand.

- **Its reach.** A task reaches each live delegate of a live gathering
  that is its own live delegate as it reaches its own live delegates,
  for every act the core and the tasks child admit by that reach, each
  within the task's own authority as on its own delegate:
  - words, a question and an answer (`messages.md`, 5, *By
    reference*), and an introduction of two tasks it reaches;
  - a deferral until its end (`deferrals.md`, 3), the deferral's watch
    admitted by the same reach;
  - a dependency on it, in the task's batch (`README.md`, section 4)
    or its amendment (`changes.md`, 2);
  - an amendment, a release, a measure and a cancel of it
    (`changes.md`; `lifecycle-holds.md`, 1).

  Nothing is introduced and no reference is kept, so `tasks.references`
  counts none of it. The reach is read from the tree as each act is
  admitted, by the core's check and the tasks child's alike, the same
  rule in both.
- **One level.** Through a gathering, a task reaches its delegates and
  nothing below them: a task below a gathering's delegate is that
  delegate's to steer, and no act above reaches it from above the
  gathering, though a task's acts otherwise reach any task below it
  (`changes.md`, *Who may*). So a chat steers its milestone's goals,
  never a goal's changes. What the task reads keeps its own rule, any
  depth below it (`../engine/executors-tools.md`, 1, *Below it*), and
  so does what its amendment may name as a dependency (`changes.md`, 2,
  *What may be added*), a wait and no steer.
- **While it lasts.** Each act is judged as it is admitted: a delegate
  that has ended, a gathering that has ended, and a gathering no longer
  the task's delegate, moved to a party (`changes.md`, 6) as temper's
  closed chat's work is moved to its person
  (`temper/docs/design/domain/copies/README.md`, 5), are out of its
  reach, refused as any task it does not reach.
- **Its authority and the gathering's.** An amendment through a
  gathering is admitted within the task's own authority and within the
  gathering's. A delegate's budget is the gathering's to give: a
  widening of it is judged against what the gathering has left, and
  the gathering stays its funder, its reservation resized, never the
  amending task, as a widening of a delegate another funds would make
  it (`../authority-budgets.md`, 1, *Whoever widens a task funds it*).
  Every other part of a widening falls within both authorities. One
  beyond either is refused, naming what it lacked and whether a
  proposal could be accepted, and proposed where the task asks
  (`proposals.md`), as any.
- **Its acts are its own.** Each act names the task as its maker, in the
  delegate's history and the task's calls, as on its own delegate. A
  party stays above it: a party's acts on the delegates are as before
  (`../people/acts.md`, 1), and a hold a party placed is lifted by a
  party alone, the task's release of it refused naming its owner and
  proposed where the task asks (`lifecycle-holds.md`, 2).
- **No wake of its own.** Reaching the delegates changes nothing of what
  reaches the task: their results reach the gathering (4), their
  questions pass to the first reader above it (4), and their proposals
  and escalations to the first task above that decides them
  (`proposals.md`, 3), as before. A task that wants a delegate's end
  defers a question until it (`deferrals.md`, 3 and 4).
- **In its brief:** its plan section shows the gathering's live
  delegates under it, with the revisions its acts name, and the acts
  that reach them (`../engine/briefs.md`, 1, *The plan's lines*).
- **Why.** Without it, nothing but a party steers a gathering's
  delegates, and the task whose plan they carry can only ask its person
  to act for it. One level keeps each delegate's own work its own
  designer's, as a goal's changes are the goal's. Turned down: an
  introduction per delegate, which counts against `tasks.references`,
  takes an act for each, and gives words alone; and stepping the
  gathering, against section 4.

## 7. Its world

Focused stories in the tasks world (`jig/tests/tasks`): a gathering made
and refused by its shape; concluded with no delegate and ended at once;
concluded with delegates live and ended with the last of them, its
words counting each ending; a batch beneath it refused once concluded; a
cancel of it concluded or not; a hold that keeps it from ending until
its release; more delegates over its life than its inbox holds; the
latch across a restart; a delegate's words and question to it reaching
its person's inbox, the question answered there and refused to the
gathering, the words marked read, both kept across a restart, and both
refused at the delegate's entrance under a deployment's gathering;
words passing it and a procedure beneath it that takes none, to its
person, and a procedure that takes none passing them to the agent
task above it in a work. A gathering with
a closer: refused where its delegation lacks the closer's procedure;
concluded with no delegate, making its closer and ended by the
closer's success with its result; a root's batch beneath it admitted
once concluded where a party's is refused, its closer made only once
that delegate has ended, and neither the closer nor that batch counted
in its words or counts; a closer ending failed, and one cancelled,
holding it, a release making the closer again and a cancel ending it
cancelled; all of it across a restart. The core
configuration tests check a chosen template ended by `Requester` with
no conversation accepted as a gathering's, one with a conversation
still checked as an agent's, and a named charter's template ended by
`Requester` with no conversation refused. The core world (`jig/tests/core`) has a party's
`Create`, `Delegate` and `Conclude` through to its end, and the client
protocol world (`jig/tests/client-protocol`) the requests and its
document on the wire. A gathering started beneath a conversation: made
by a party's `Delegate` carrying recipes, funded from their pool, its
delegates made beneath it and concluded by that party; its delegate's
question waiting with the conversation for its person, answered by
them and refused to the conversation; one made by a `Delegate`
carrying no recipes, or by a run's delegation, refused. Its requester
task steering it (section 6): words, a deferral until one delegate's
end, an introduction of two, a dependency added between two, a budget
widened within the gathering's and refused past it, a release, a
measure and a cancel, each on a delegate of its gathering delegate,
the delegate's history naming the task; each refused on that
delegate's own delegate, on one whose gathering has ended or was moved
to a party, and on a delegate of a gathering that is not the task's;
and its brief's plan lines showing the gathering's live delegates.

## 8. Later

- **A task line's `concluded`,** for lists that show it without the
  document: an application's need first.
- **A gathering made by a task's own run,** gatherings within
  gatherings, a `Conclude` in a compound request, and proposing a
  `Delegate`: none until wanted.
