# Goals

Kind: concept

A goal is a tracked task: work given a numeric priority, which orders the goals' listing and the work waiting for resources, and whose tree is its plan.

## What it is

- **A goal is a task that is tracked,** at a priority, a number;
  any task can be one, a delegate among them. `task show` prints its
  tracking as `priority P`, and an untracked task's as `untracked`.
- **Its plan** is its tree of delegates: `task show` prints it in one line,
  `plan:` and how many live delegates run, wait or are held below.
- **The goal template,** template 2 in the stock settings, makes a
  tracked task at priority 1.
- **Plan, tasks, land whole** describes a goal that holds a goal branch.
  Start it through a project way. Child changes, including those
  made from its subtree, land into that branch when their landing destination
  is left out. An ordinary child cannot name a destination outside it. The goal
  lands its held branch into the base as one separate change after its
  work and checks complete.
- **The goal agent's models:** when neither the start nor the way names a
  main, the designer takes the charter's first phase. The coordinator
  takes its later phase if it has one, otherwise its first. The stock ways
  name no models. Stock charter 5 starts its first order with Opus 5.5
  `xhigh`, then GPT-6.2 Astra `xhigh`, and its later order with Opus 5.5
  `high`, then GPT-6.2 Astra `high`.

## How it changes

- **Made a goal:** start in a way whose recipe makes tracked work. A
  standing role does this with `start` in its granted ways. An agent in
  running work can use `start` along its recipe's delegation edges. A
  chat can offer a way; its person accepts before any work starts.
- **Asked to agree first:** `agree` on an agent recipe start makes the
  task owe its requester a question. Until that answer, it cannot start
  a change. A goal with a person as requester asks them through a person
  task; a question from work requested by a chat reaches the person's
  inbox. Answering wakes the goal; earlier spending still counts against
  its budget.
- **Reprioritised:** an amendment of its priority alone needs no
  spec revision; tracking an untracked task, or untracking a goal,
  names the spec revision the amender saw.
- **Ended** as any task ends (temper help task).

## What temper guarantees

- **The listing's order:** `task list` ordered by priority lists the lower
  number first, then by task number.
- **Waiting work in the same order:** among tasks waiting for the same
  write hold, or for a slot to run in, temper starts the one under the
  lower priority number first, each task taking its nearest goal's
  priority; a task under no goal waits behind every goal's, then the
  earlier wait goes first.
- **No interruption:** a new priority does not stop or restart a run
  in progress.

## Acting on it

- **ctl:** `work start --project PROJECT --way goal --as-allowed TEXT`
  starts in the offered way named `goal`. Use `way list --project PROJECT`
  to see which ways the project offers and what they take. Give a named
  budget with `--budget AMOUNT` to leave room for other starts.
  To start beneath a gathering, give `--into TASK` instead of `--way`;
  the gathering's recipe decides what it adds. The first line of TEXT
  is the title, warned past 60 characters. See `temper help ctl-work`
  for deadlines, priority, model choice, dependencies and landing values.
  When the way names no `later` main, `--model` sets the model for every
  run, the designer's and the coordinator's alike.
  `--speed SPEED` needs `--model`; choose a speed from `model list` or
  `standard`. A faster speed costs more. Omit it to use the charter's
  speed or the model's default.
  `task list` lists a project's goals, tracked alone and
  ordered by priority; `task show` reads one; `task amend` changes its
  priority or its tracking; `proposal decide` accepts a proposal that
  makes one.
- **An agent in running work** can use `start` with `advisor` for an
  untracked reader that cannot delegate or change anything. It can
  reprioritise its delegates with `amend`.

## Limits

For the configuration members that need a restart, read `temper help configuration`.

- The selected way, not ctl, chooses the executor.
- temper has no board to reorder goals: each changes by its own
  amendment.
