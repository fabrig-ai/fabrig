# Template

Kind: concept

How a new task of one shape is filled: who runs it, the result it gives, what it may spend, by when it ends, and how it is kept.

## What it is

A template is a setting, `template N`, numbered from 1. It is a recipe,
never an executor: a client fills it, with what its creator gives, into
a request for a new task, which temper checks as it checks any request.
The project's chat recipe resolves to template 1, run by charter 17.
Stock agent work resolves to template 2 unless its recipe names another shape.
Template 5 is Ask temper, run by charter 11; `chat start --template
ask-temper` (or `--template 5`) starts it without a copy.
Templates 4 (`draft-goal`) and 6 (`design-session`) are retired. The
stock also offers template 7 for a standing role and 8 for a milestone.
Numbered: the stock's templates take 1 to 32, and your own 33 to 64; a
template below 33 that the stock doesn't have is refused.

A template can have a name beside its number: 1 to 32 lowercase ASCII
letters, digits and `-`, with a letter first. A stock template's name is
reserved to it, even if it is removed, and cannot be changed. Give your
own template a name with `name` when you set it, or rename it by setting
it again. Names are unique within their kind. `temper ctl` takes the
name wherever it takes the template's number; references in settings
files still use numbers.

A template holds:

- its name, as clients show it;
- its executor: an agent under a charter it names, or the creator's
  choice;
- its result: a report, a verdict among choices, a connector's result
  such as a change, or an approval;
- the task's authority: its creator's role, as many levels of delegation
  shallower as it says;
- its budget: an amount, as much as the creator has left (with a cap or
  none), or the creator's to give;
- its deadline: none, a span from the task's making, or the creator's to
  give;
- whether it is tracked, with a default priority;
- its flags: whether the task is a conversation, whether it is listed
  once ended, how long it is kept, and what ends it;
- its label, a number that groups ended tasks in lists;
- the grace a chat's close gives its runs;
- its model choice: the first main (model, effort and speed) and
  sub-agents, plus a `later` main and sub-agents for every run after the
  task's first activation.

In temper's settings file, a template that gives a choice must name its
main. An omitted sub-agents list in a choice means no sub-agents.
Each setting's type and bound are in `temper help settings-fields`.

## How it changes

A change of a template reaches the tasks made from it after the change.
A task keeps the values it was made with. A project's policy may
override, for its own tasks, a template's executor, budget, deadline and
default priority (`temper help policy`).

A removed template is no longer offered, and a change that leaves a
policy's override naming it is refused.

## What temper guarantees

- A template grants nothing: a task made from it is checked against its
  creator's authority, as any request is.
- A template's charter is offered, and its models are ones that charter
  offers, each with an effort the model takes.
- On a later run, take each `later` member the choice names, otherwise its
  first member. At every run the charter fills any member still left out;
  a template with no choice leaves them all to the charter. The run takes
  a main left out from that phase's order, falling back through models
  with usable accounts, and sub-agents left out from that phase's
  sub-agents. See `temper help charter` for the order, sub-agents and later
  phase.
- A task that its requester alone ends is a conversation, under a
  charter the template names.
- A template's grace is at most the deployment's limit for one.

## Acting on it

- `temper ctl`: `settings show template` reads one; `settings apply`
  and `settings propose` change it. Without `--template`, `chat start`
  starts a chat with its own copy. Only Ask temper starts from a template
  here. `work start` takes
  a project's way, not a template; see `temper help ctl-work`.
- `me` gives each project's templates, with its policy's overrides
  applied.
- A run offered the settings family reads templates with the host tool
  `settings`.

## Limits

For the configuration members that need a restart, read `temper help configuration`.

- `chat start --template` refuses any template other than Ask temper
  before sending a start (exit 1), naming the project's ways.
- A template whose result is an approval is accepted, but an agent given
  one can only fail.
- A template with `shallower` 0 is accepted, but no task can be made
  from it.
