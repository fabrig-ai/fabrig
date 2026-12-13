# Authority: budgets and spend

## 1. Budgets and spend

- **Four numbers per funder:** its budget (what it was given), what it
  has spent itself, what the ended tasks it funded spent, and what it has
  reserved for the live tasks it funds. What it has left is its budget
  less the other three, and never below zero. A task is a funder; so is
  each party's pool and each project's spend, per period, whose numbers
  the tasks child domain keeps too, in the store (engine/decisions.md, 1.4).
  Opening a period or carving a pool that needs a new funder past
  `tasks.funders` is refused `Busy`, with cause `Funders` and the bound.
- **Every reservation records its funder:** the task above, a party's
  pool, or a project's period. A batch reserves each delegate's budget
  from its creator in the commit that makes it; an accepted proposal
  reserves from its accepter.
- **`AsAllowed`.** A batch may give a task's budget as `AsAllowed`: as
  much as fits under its creator when the batch is admitted. This child
  resolves it as it checks the batch (`authority-checks.md`, 1.1), since what a pool has left is
  a live number no client can read without racing:
  - *for a party,* what their pool has left, capped by their role's
    spend;
  - *for a task,* what it has left;
  - *never more* than the cap the batch names with it, if it names one.

  At most one task of a batch gives `AsAllowed`, so what is left is never
  shared out by order: a batch where two do is refused as not well
  formed (tasks/README.md, section 4). It is resolved after the batch's named
  amounts are counted, from what they leave. The answer says what was
  given, and the task keeps that amount, as it would one given by hand.
  One that would give nothing is refused as lacking budget, saying what
  is left. A proposal names amounts, since what it needs is known before
  anyone covers it: a proposed batch giving `AsAllowed` is refused as
  not well formed (`authority.md`, section 9).

  One proposal is the exception: one the application makes from its own
  tool call, its batch carrying recipes and its tasks to be the
  accepter's (`tasks/recipes.md`, 3; `tasks/proposals.md`, 5). Its root
  takes its budget from its recipe's template; where that gives none, it
  is `AsAllowed`, resolved at the acceptance against the accepter as a
  party's batch is: what their pool has left, capped by their role's
  spend, with no other cap, figure or bound. Where it waits, it is
  judged at what that would give at each decision: a holder whose
  resolution gives nothing does not cover it, and an acceptance that
  would give nothing is refused as lacking budget, saying what is left.
  The proposal says which it takes, the recipe's amount or as allowed
  from the accepter's pool, in its reason, the application's words; the
  acceptance's answer says what was given. A proposal of jig's
  `propose` tool, or one carrying no recipes, still names amounts.
  temper's standing role proposing a gathering to its person is the one
  such proposal (temper's `temper/docs/design/domain/ways/README.md`,
  10).
- **A deadline given as a span.** A batch may give a task's deadline as
  a span: that long after the decision that makes the task, a batch's
  admission or the acceptance of the proposal that asks for it. This
  child makes it a wall from that decision's wall time as it checks the
  batch (`authority-checks.md`, 1.1), before the deadline is checked against the creator's,
  and the task keeps the wall, as it would one given by hand. A
  proposal keeps the span until it is accepted. So a request names no
  clock of its sender's, and is the same ask each time it is sent
  (`../client/domain/contract/requests.md`, 1).

  Every check that judges a span against a wall, a bound's or a
  holder's deadline, judges the wall it would make at that check's own
  decision: the decision's wall time plus the span. A batch is judged
  so at its admission; a proposal at its admission (the ceiling, whether
  it could be accepted, where it waits), each time where it waits is
  decided again, and at its acceptance, by the accepter's authority,
  with the wall the task then keeps; and the acts a document offers, as
  the engine judges them. So a waiting proposal's span ages: one that
  fit its holder when proposed may not when accepted, and that
  acceptance is answered as any beyond its accepter's authority (`authority-checks.md`, 1.1),
  for the holder to pass the proposal up (tasks/proposals.md), or
  refused past the project's ceiling.

  A delegate gives its deadline as a run's call can: a span, or none,
  and then it ends with its creator's, as no delegate's deadline is
  later than its creator's (`authority.md`, section 5).
- **When a task ends,** in the commit that ends it, its reservation is
  released: its unspent budget goes back to its funder, and what it and
  the tasks it funded spent is added to its funder's "spent by ended
  tasks". Spend climbs the chain one end at a time, to the pool or period
  at the top, and is never counted twice nor lost.
- **A task moved** to a new requester (tasks/changes.md) is funded
  anew: its old funder is given back what the task has left and keeps
  what it spent; the new funder reserves what the task has left from its
  own.
- **Whoever widens a task funds it.** An amendment that widens a task's
  authority (`authority.md`, section 5) is funded by whoever gives the widening: its
  amender, when it is within the amender's own authority, or its
  accepter, when it was proposed (`authority.md`, section 9). From that commit, the
  giver is the task's funder:
  - *when it already was,* its reservation is resized to the task's new
    budget;
  - *otherwise,* the task is funded anew from it, as a moved task is:
    its old funder is given back what the task had left and keeps what
    it spent, and the giver reserves the task's new budget less what the
    task spent. Its requester, its tree and its delegates' funding stay
    as they were. A closer so funded anew keeps its funds apart from
    its task's runs (`tasks/lifecycle-endings.md`, 3).

  An amendment that only narrows a task's authority, or changes none,
  leaves its funder as it was, a lower budget giving the difference back
  to it. So a task has one funder, and a widening is never split between
  two.

  A party gives from their pool in the project's open period, which the
  widening's decision opens where it is not open yet, as an acceptance's
  does; a task gives from its own numbers. So a party's widening of a
  task funded from an earlier period's pool, their own included, funds
  it anew from the open one, and a task's widening of a delegate another
  funds makes the amending task its funder, but for a gathering's
  delegate its requester task steers, whose widening the gathering
  gives from what it has left, staying its funder (tasks/gatherings.md,
  6). Every amendment names its
  giver so: a party's, alone or in a compound request (people/acts.md,
  1), a run's and a procedure step's. What a widening needs from its
  giver is what it reserves: the new budget less the task's budget where
  the giver already funds it, and otherwise the new budget less what the
  task and the ended tasks it funded spent. A party's widening is judged
  by that need (`authority-checks.md`, 1.4).
- **No overrun is recorded** while budgets are on (section 2). Every
  charge is reserved before it is made, or, for a program backend's
  completions, held in its run's reserve (below), so what is recorded
  against a task never passes its budget. A task left with too little
  for its next run or effect waits, or is held for its budget
  (tasks/lifecycle-holds.md, 1). Figures that passed a budget while
  budgets were off stay as they are, and find nothing left.
- **Periods.** A project's spend and a party's allotment are per period.
  A reservation counts in the period that funded it, and what it returns
  goes back to that period, so a reset frees nothing reserved. A
  recurring task's budget is carved again each period (tasks/README.md,
  section 5).
- **A zero-budget task may outlive its ledger.** A pool's, a recurring
  task's or a period's ledger closes once nothing is reserved on it and
  its project has a newer period (`../protocol/store/README.md`, 10.1).
  A task whose budget is 0 reserves nothing, so the ledger funding it
  may close while it lives; it alone can, since any budget keeps its
  ledger's reservation above 0. Its priced work is charged to its
  project's current period. A restart accepts it, and its end releases
  nothing and posts nothing to the closed ledger: what it and the tasks
  it funded spent, if anything, is added to its project's current
  period's "spent by ended tasks", the newest live period. No ledger is
  kept open for it, and it is never moved to another funder.
- **A change of spend per period resizes what it opened,** in the
  decision that commits it: the project's spend its open period, and a
  role's (`RoleSpend`, its spend alone, or a whole role's edit that
  changes it) the open pool of each party holding it, one set by hand
  among them (people/acts.md, 1). Each budget
  becomes the new spend, or what it has reserved and spent when that is
  more: a raise funds the next root task at once, and a cut takes
  nothing back. A pool reserves its budget from the project's period,
  so a role's raise that the open period has no room for is refused
  whole, naming what the period has left: its owners raise the
  project's first. A project's spend below a role's is refused as well,
  so a cut goes the other way, the role's first. Its writes are a pool per party in the role, within
  the project's parties (engine/README.md, section 7), all checked before
  any is made.
- **Periods are the application's to say.** The engine keeps no
  calendar: a period begins when the application's root says so
  (engine/vocabulary.md, 1.1), and the root may say when the next begins, if its
  source knows (a deployment configured with a monthly period does).
  The core keeps that with the period's record, and a project's
  document shows it (`../client/domain/contract/documents.md`, 1).
- **Standing work renews by period.** A standing task, recurring, a
  standing procedure (connectors-procedures.md, 1.6) or an agent task made standing
  (tasks/standing.md, section 4), has its tasks and its spend
  carved again from the project's spend each period, so a watch that
  runs for months never exhausts its allotment of tasks. Its delegates
  keep their reservations in the period that funded them, and return to
  it. A renewal that needs a new funder to archive the old allotment
  but finds `tasks.funders` full is refused, naming the table and its
  bound, and leaves the old allotment in place.
- **What is spent:**
  - *LLM completions,* priced as they are spent, on either backend. A
    run's assignment carries its models' prices (engine/executors.md, 1), from
    configuration, in the deployment's unit: input, cached input, cache
    writes when priced apart (at the input's rate otherwise), and
    output. A run prices each completion it makes, its sub-agents'
    included, and reports what it spent with each turn it commits
    (engine/executors-transcripts.md, 1), and the whole with its answer. The core charges
    each turn as it commits it.
  - *Priced effects.* A connector may price a kind of effect, in the
    deployment's unit: an environment for a week, a scale-up for a day.
    The price is the effect's maximum cost, part of its description when
    it is decided, checked against the task's budget as part of the
    effect's check (`authority-checks.md`, 1.2), and charged in the commit that decides it.
    What the connector later finds it cost below that is returned when
    it says so; it never charges more.
- **A run's budget** has turns, spend and time, and a reserve of turns
  and time for finishing: its turns, time and reserve its charter's, its
  spend its task's share for a run (below), reserved from what its task
  has left in the commit that claims it. The agent enforces it exactly
  (smith's `domain/budget.md`; hosts/charters.md): it reserves
  each completion's maximum cost before making it, winds down on its
  reserve when the rest is spent, and ends for its budget a completion
  that does not fit what is left at all. On a program backend, which
  makes its own completions so that the agent cannot reserve one before
  it is made (smith's `protocol/programs.md`, section 7), the program
  may take one turn past where the run should wind down, at most one
  completion of its main model, and that turn is spent within the one
  more its reserve holds (below). So a run never spends past its budget
  on either backend, and stops a little early rather than late.
- **A run's spend holds its reserve and one completion more.** The
  reserve's spend is its turns, each at the main model's most costly
  completion: a window of input at its highest input rate, plus its
  output at the output rate. The core places a run only if its spend
  holds the reserve's and one more such completion, and on a program
  backend one more again, for the turn the program may take past the
  wind-down, so the agent never refuses it for its budget; a task whose
  budget left cannot fund that waits, or is held for its budget (`authority-checks.md`, 1.3).
  The source its check chose says which backend the run has
  (accounts-sources.md, 1).
- **A run holds back at most half of what its task has left, where half
  funds a run.** A run's spend is its task's share for a run: what the
  task has left, and, in a task whose authority may start a delegate
  (its delegation names a kind, and a task and a depth above zero),
  half of what it has left, rounded down, where that half is above the
  deployment's `minimum_run_spend`; either way at most the deployment's
  `maximum_run_spend`. The other half stays with the task while the run
  is live, so the delegates it makes and the changes an application
  makes for it are funded from it: a batch carves them from what the
  run's reservation leaves (`authority-checks.md`, 1.1), as before. A task that can start no
  delegate (a person's task in no project, `authority.md`, 6.1; a delegate whose
  creator gave it no delegation) has nothing to keep that half for, and
  its run takes what it has left, capped.
- **Where half is too little, a run takes what is left.** No run is
  placed whose spend is at or below the deployment's minimum (`authority-checks.md`, 1.3), so
  a delegating task whose half is there would wait, or be held for its
  budget, though what it has left would fund a run: under temper's stock
  figures, where a run's minimum is half its cap
  (`temper/docs/design/protocol/configuration/stock.md`), a goal funded
  at most the cap would never run. Its share is what it has left,
  capped, as in a task that can start no delegate. Its run then keeps
  back for its delegates only what the cap leaves, and a batch it makes
  is carved from that, refused as lacking budget where it does not fit
  (`authority-checks.md`, 1.1), until the run ends and gives back what it did not spend. With a
  minimum of 50 and a cap of 100, a delegating task's share is 50 with
  50 left (no run), 99 with 99, 100 with 101, 51 with 102 and 100 with
  300: the share falls where half first passes the minimum, since above
  it the half rule holds unchanged.
- **The share is one function's.** It reads the task's authority as it
  stands, not how many tasks it may still make. Since the share is
  reserved like any run's spend, from what its task has left and never
  more, recorded spend still never passes a budget (`authority.md`, section 1), and what
  the run leaves unspent goes back to its task when it ends. A task
  whose share is too little for a run, at or below the deployment's
  minimum or short of the reserve and the completions above, waits, or
  is held for its budget, as one with too little left (`authority-checks.md`, 1.3;
  tasks/lifecycle-holds.md, 1). A delegating task whose half is above the
  minimum but short of the reserve keeps the half rule, and so waits or
  is held even where what it has left would fund the run (`authority.md`, section 12).
  One function of this child,
  `run_spend(rules, budgets, authority, numbers)` beside `left`,
  computes the share, the deployment's cap while budgets are off
  (section 2), and every run check the core makes asks it: a claim's, a
  start's, a due agent's readiness and a write a run's preparation
  names.
- **Spend lost with a worker.** A turn's spend is recorded when the turn
  commits. A worker that dies loses the turns it had not had
  acknowledged, and what they spent was spent but never recorded; the
  next attempt is budgeted from what the store recorded. That spend is
  the only spend beyond a budget, bounded by the turns and bytes a run
  may keep unacknowledged (hosts/hub.md, 4) at its models' prices.
- **Time is a deadline.** A task past its deadline is held, and its
  requester told. A task parked when its wall passes is made due then, so
  the hold doesn't wait for its next word; one running finishes its run
  first. Its delegates' deadlines are no later than its own.
- **Load is not spend.** A connector's requests to its system are its
  load (connectors.md, section 13).

## 2. Budgets on and off

- **One switch for the deployment.** Budgets are *on* or *off*, one
  value for the whole deployment (`Budgets`), beside the rules and
  never a member of them. On, every check judges spend as section 1
  and `authority-checks.md` say. Off, no check refuses, answers
  propose, holds or makes anything wait for spend: each figure is
  still worked out, reserved, charged and recorded as section 1 says,
  and only the judging of it stops, so that turning budgets back on
  has true figures to judge. The switch changes enforcement, never a
  figure.
- **What off stops.** Each check's spend part answers allow, and the
  rest of the check stands:
  - *a batch's* (`authority-checks.md`, 1.1): a member's spend against
    its creator's budget, what it has left or its role's spend, the
    batch's sum against what its creator has left, and a pool's or a
    period's room for what it reserves. A budget given `AsAllowed` is
    resolved as on, from the same figures, and one that gives nothing
    is admitted with nothing, not refused;
  - *an effect's* (1.2): its price against what its task or a party's
    pool has left, and a procedure's effect waiting for its period's
    funds;
  - *a run's* (1.3): its spend against what its task has left, the
    deployment's minimum, its task's budget and the spend ceilings;
  - *a party's request* (1.4): what it gives against their pool and
    their role's spend, a widening's need, an acceptance's funding,
    a pool's budget against its role's spend, and a role's raise
    against its period's room (section 1, *A change of spend per
    period*);
  - *a proposal's place* (`tasks/proposals.md`): whether a holder
    covers it is judged without spend, so none is passed over for its
    budget;
  - *the spend ceilings* of the project's policy and the deployment's
    rules, as bounds on a figure a check is given.

  Judged as on: executors, charters, models, tools and grants, tasks
  and depth, deadlines, the requirements, the ceilings' other
  dimensions, a project's spend against its roles' (a figure's shape,
  not a lack of funds), the deployment's limits, and each figure's
  arithmetic.
- **A run's spend is the deployment's cap.** Off, `run_spend` gives the
  rules' `maximum_run_spend`, whatever its task has left or may
  delegate, and the claim reserves it from its task as on, so the
  task's figures may pass its budget. smith enforces it exactly, as
  any run's spend: the cap is each run's guard against a loop that
  never ends, and a run it ends is followed by its task's next. The cap
  is still judged against the run's reserve and its completions
  (`authority-checks.md`, 1.3), since smith would refuse a run whose
  spend cannot hold them: a deployment whose cap cannot holds the task
  for its budget, on or off, and its owners raise the cap. A run's
  turns, time, reserve and deadline are as on.
- **Figures past their budgets.** Off, what is charged and reserved
  may pass a budget, a pool's or a period's; what is left stays at
  zero, never below. Section 1's ledger holds as it is: a task's end
  releases its reservation, its unspent budget, none where it spent
  more, going back to its funder, and what it and the tasks it funded
  spent is added to its funder's "spent by ended tasks", never lost nor
  counted twice. What a move or a widening reserves anew, the task's
  budget less what it spent, is zero where that would be below it.
- **Switching.** An owner of the deployment switches budgets with
  `SetBudgets` (`people/acts.md`, 1). The decision that commits it
  writes the deployment's row, moves every `me`
  (`../client/domain/contract/documents.md`, 1), and every check from
  the next judges by it:
  - *off:* in that commit, every task held for its budget is released,
    due again, and where each pending proposal waits is decided again,
    so that one passed over for its holder's budget waits for the
    nearest holder that covers it now;
  - *on:* nothing moves in that commit. Each task is judged at its next
    decision as section 1 says, one that spent past its budget while
    off held for its budget at its next run, as one that ran out is;
    the project's spend, the roles', the pools and the tasks' budgets
    are what they were configured and given, nothing set again;
  - *either way,* a live run keeps the spend its claim reserved, and a
    set to what the switch already is writes nothing and is answered
    as set.
- **Where it is kept.** The switch is a member of the deployment's row
  (`../protocol/store/keys.md`, 1.4), read at every decision from the
  core's memory. A fresh store takes the application's value, given
  with the core's configuration (`Config`'s `budgets`; jig's reader of
  the engine's document gives on, `../protocol/configuration-engine.md`),
  and no document, setting or proposal names it. A store with a row
  keeps its own, whatever the binary gives; a row written before the
  switch reads on, its schema's default, since every deployment then
  judged budgets. So an upgrade changes nothing, with no written job,
  and a new deployment starts as its application says.
- **Why so.**
  - *Not the largest budgets:* a batch reserves each delegate's budget
    from its creator (section 1), so a child given the most would
    leave its siblings nothing.
  - *Not a member of the rules:* a change of the rules stores them whole
    (`engine/settings.md`, 1), so seeding the switch on that way would
    pin every other member of an existing store's stock rules.
  - *Not a setting:* a setting follows the binary's default until a
    change names it, so an existing store would need a written job to
    seed on (`../protocol/store/layouts.md`, 6), and a setting is
    changed, proposed, restored and shown through the settings'
    surfaces, which an application may keep to its owners alone. The
    row's schema default gives an existing store on with no job, and
    one act changes it.
