# Budgets off, unseen by agents

Draft, 2026-12-06, from a chat with the user (task 37010). Budgets are
off by default for v0.1.0 (jig's `domain/authority-budgets.md`, 2):
nothing is refused, held or made to wait for spend, and no page shows
what budgets say (`../client/pages/shared-behaviour.md`, 1, *Budgets
off*). Agents still meet budgets. A chat that offers a milestone is
refused until each of its goals names a budget, and the user has been
telling chats to pick any figure the tool takes. This draft makes
budgets invisible to agents while they are off, as they already are to
people: an offer needs no figure (3), its words name none (4), and the
chat's brief says how to write a milestone's goals before a refusal
does (5). An offer made while off and accepted after an owner turns
budgets on is refused (6).

## 1. In one page

- **What it is for:** while the deployment's budgets are off, an agent
  never needs a budget figure to make an offer, and nothing an offer
  shows its person names one.
- **A milestone's goals without budgets** (3): off, a goal in
  `<documents>/goals.md` with no `Budget:` line is admitted and kept
  with no budget; accepted, it is made with none, as jig admits while
  off.
- **An offer's words without spend** (4): off, the prompt code computes
  for an offer leaves out ``It may spend up to AMOUNT.``
- **The brief names the goals file** (5): an exit that makes a
  milestone says, in the chat's Exits section, where its goals go and
  their form, naming `Budget:` only while budgets are on.
- **Turned on after an offer** (6): an offer whose goals were kept with
  no budget is refused at its accept while budgets are on, nothing
  made, so that the chat delivers it again with budgets.
- **Unchanged** (7): the switch and its one surface, jig's checks, the
  `delegate` tool's form, smith's run budget, the charters' and help
  pages' words, and what `temper ctl` prints.

## 2. Seen

- **The refusal:** a chat delivering for `milestone` is refused at
  admission, ``documents/goals.md:4: goal `reads` gives no `Budget:`,
  and way `milestone` sets none for its goals``
  (`../domain/copies/offers.md`, 2.1, *Checked at admission*). The
  stock `milestone` way and fabrig's both set no budget on their goal
  recipe, so every goal needs a line of its own, whatever the switch.
  The check never reads the switch, and a focused test holds that
  refusal with budgets off
  (`temper/tests/engine/domain/tests/suite/forge_routes/work/copies/multiple.rs`,
  `only_a_gathering_refuses_bad_goals_and_overlong_titles_before_a_push`).
  The accept already skips its own spend check while off: the
  milestone's `--budget` against its goals' sum is judged only while
  on, though `../domain/copies/offers.md`, 3.1 doesn't say so.
- **Learnt by refusal:** nothing tells a chat about the goals file. Its
  brief's Exits section (`../domain/copies/README.md`, 4, *Exits*) gives
  each exit's headline, line and way; the chat charter and the help
  pages don't name `goals.md`. A chat learns the file from its first
  refusal, ``…which you haven't written``, then its budget from the
  second.
- **The offer's words:** an offer's prompt ends ``It may spend up to
  60.`` where its goals or its start recipe give a budget
  (`../domain/copies/offers.md`, 2, *Its prompt*), whatever the switch,
  and the pages draw it while hiding every other budget.
- **Already off:** jig refuses nothing for spend; temper's own spend
  checks (a start's, a `change`'s, a follow's, a goal's, a repair's, a
  milestone's accept) run only while on; the pages show no budget.

## 3. A milestone's goals without budgets

- **Admitted:** while budgets are off when a delivery is admitted, a
  goal with no `Budget:` line, where the way's `gathers` recipe sets no
  budget, is no fault (`../domain/copies/offers.md`, 2.1, *Checked at
  admission*). The other faults stand as they are.
- **Kept with none:** its budget is kept as 0, with no budget line, the
  form a goal kept today already has. A goal with a `Budget:` line, or
  under a recipe that sets one, is kept as today: the file's form is the
  same on and off, and the switch changes enforcement, never a figure
  (jig's `domain/authority-budgets.md`, 2).
- **Accepted with none** (`../domain/copies/offers.md`, 3.3, step 2):
  its goal is made with its kept budget, 0 for one kept with none. While
  off, jig admits it, since no spend part of a check refuses, and each
  of its runs spends the rules' cap as every run does while off (jig's
  `domain/authority-budgets.md`, 2, *A run's spend is the deployment's
  cap*). Its `change` calls are refused for no share's size while off
  (`../domain/agent/tools-change.md`, 1).
- **Why none, not as allowed:** a goal given `AsAllowed` from its
  milestone takes all the milestone has left, and the next one takes
  nothing (`../domain/milestones.md`, 4, *Its budget*), so figures would
  depend on the file's order. None is the figure that was given, the
  same for every goal; spend is still recorded against it.

## 4. An offer's words without spend

- **Off when the offer is kept:** the prompt
  (`../domain/copies/offers.md`, 2, *Its prompt*) leaves out ``It may
  spend up to AMOUNT.`` for every exit: a landing exit's start budget, a
  delegate exit's, and a milestone's goals' sum. Its other words are as
  on: the stock Milestone's reads ``Its goals: shape; reads, after
  shape; pages, after shape and reads. Each goal lands after CI, once
  up to date.``
- **Its figures kept:** the offer still keeps its recipe's spend and
  each goal's budget (`../domain/copies/offers.md`, 2, *The host keeps
  it*). Only its words change.
- **As kept:** a prompt is drawn as kept, so a switch after the offer
  leaves its words as they were; its next delivery's prompt follows the
  switch.
- **`temper ctl`** prints each goal's budget as it does now, on or off
  (`../client/ctl/tools-reads.md`, 1, `deployment budgets`). The pages
  draw no goal's budget.

## 5. The brief names the goals file

- **Where:** the chat's Exits section (`../domain/copies/README.md`, 4,
  *Exits*), in the line of an exit whose start is a gathering, after its
  line and its ``Accepting it lands…`` sentence, before how to deliver
  for it.
- **Its words, off:** ``Write its goals in `documents/goals.md` first:
  a line `## name: Title` for each, then `After: name, name` where it
  waits for goals above it, then its words.``, `documents` the
  directory's name as the brief's Documents section gives it.
- **Its words, on,** where the `gathers` recipe sets no budget: the
  same, with ``, a line `Budget: AMOUNT` `` after the `After:` clause.
  Where the recipe sets one, as off.
- **The rest is the refusals':** names' form, 16 goals, a title's 120
  bytes and the milestone title's 60 characters stay in the admission's
  faults (`../domain/copies/offers.md`, 2.1, *Its faults*), which name
  the line.
- **Bounds:** the Exits part keeps its byte bound; a project whose
  exits pass it is cut as any part is.
- **Read at each run's start,** as the section is, so a switch reaches
  a chat's next run.

## 6. Turned on after an offer

- **Refused at the accept:** while budgets are on, an accept of an
  offer with a goal kept with none, with no budget line where the
  recipe resolved at the accept sets none, is refused before anything
  is made, beside the milestone's sum refusal
  (`../domain/copies/offers.md`, 3.1, step 1): ``offer 6's goal `reads`
  has no budget: it was offered while budgets were off; the chat
  delivers it again``. The recipe resolved at the accept is the one it
  was offered at, since a changed one is refused or offered again first
  (3.1, step 2 there).
- **Told:** the refusal reaches the chat as news kept for its next
  turn, as 3.1's refusals do (`../domain/copies/offers.md`, 5, *Told*).
  Its brief then asks for `Budget:` lines (5).
- **Rare by design:** no page turns budgets on; only an owner's
  `temper ctl deployment budgets on` does
  (`../client/ctl/tools-acts.md`, 1).

## 7. Unchanged

- **The switch,** its default, its one surface and what it stops (jig's
  `domain/authority-budgets.md`, 2): figures are still worked out,
  reserved, charged and recorded while off.
- **`delegate`'s `authority.budget.spend`** stays required
  (`temper/crates/temper-docs/help/reference/host-tools.md`); any figure
  is admitted while off, and the charters' requester protocol already
  gives 0. Making it optional is a host-tools contract version for a
  member that refuses nothing (10, question 2).
- **smith's run budget,** the brief's Budget section: a run's turns,
  time and spend cap stay real while off, the cap each run's guard
  against a loop that never ends.
- **Charters and help pages** keep their words on budgets: none refuses
  while off (10, question 3). In fabrig, most of the charters' budgets
  are the test tiers' (`tools/tiers/budgets.md`), another thing.
- **People's pages,** already as `../client/pages/shared-behaviour.md`,
  1, *Budgets off* says.

## 8. Upgrades

- **No stored or sent form changes.** A goal kept with none is the
  offer's goal record as it is, budget 0 and no budget line; the
  worker's goals already carry an optional budget. The brief's words
  and the prompt are computed, not stored forms.
- **Offers kept before this build** keep their prompts, spend sentence
  and all, until the chat's next delivery supersedes them.

## 9. Tests

Focused suites only; walk = false.

- **Admission** (`only_a_gathering_refuses_bad_goals_and_overlong_titles_before_a_push`,
  beside it in
  `temper/tests/engine/domain/tests/suite/forge_routes/work/copies/multiple.rs`):
  off, a goals file with no `Budget:` makes an offer, each goal kept
  with budget 0 and no line; with budgets on, the same file is refused
  with today's words. A `Budget:` line is kept, on and off.
- **Accept, off** (beside the milestone accepts in
  `temper/tests/engine/domain/tests/suite/forge_routes/work/copies/milestone.rs`):
  an offer whose goals have none makes the milestone and every goal,
  each with spend 0, and a goal's first run is claimed at the rules'
  cap.
- **Turned on after an offer** (beside it): an offer kept with none,
  budgets turned on with `SetBudgets`, its accept refused with 6's
  words, nothing made, the chat told; delivered again with `Budget:`
  lines, accepted.
- **The prompt** (the offer resolution's own tests in
  `temper-engine-domain-ways`): off, no spend sentence for a milestone
  with budgeted goals nor for a landing exit whose start recipe sets a
  budget; on, as today's examples.
- **The brief** (the Exits part's tests in `temper-engine-domain-forge`):
  a gathering exit's line off, on with a goal recipe without a budget,
  and on with one; another exit's line unchanged; the part within its
  bound.

## 10. Open questions

1. **An offer made off and accepted on** (6). Recommended: refuse it,
   naming why, so its chat delivers again with budgets. The other ways:
   make its goals with none and let each hold for its budget at its
   first run, as one that spent past its budget while off is (jig's
   `domain/authority-budgets.md`, 2, *Switching*), which starts work
   that stops at once; or carve the milestone's `--budget` equally,
   which the user ruled out for scripts' goals (2026-11-17,
   `../domain/milestones.md`, 4, *Its budget*).
2. **`delegate`'s budget member optional while off.** Recommended: not
   now; it refuses nothing while off, and the requester protocol gives
   0. Revisit with budgets' UX, when the tools contract next moves.
3. **Charters' and ask temper's words on budgets while off**
   (`temper/crates/temper-engine-service-stock/src/stock/ask.txt` says
   spend draws on a weekly budget). Recommended: leave them until
   budgets' story is written, since nothing refuses; a brief part saying
   budgets are off would spend every run's room on a sentence most never
   need.
