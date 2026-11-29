# A piece of work's way

Provisional, 2026-11-28, revised 2026-11-29, from `../../draft/ways.md`,
sections 4, 5, 7 and 11, and `../../draft/ways-recipes.md`, sections 1
to 4 (`../../draft/ways.execution.md`, W4 and W5). How a piece of work
picks a way when it starts, how temper resolves that way to the work's
recipes at the project's repository revision, what the work records and
starts from that record, the rule its changes add to the floor, what
reaches its requester, and what a standing role's grant lets it start
and set. A way's file is
`../../protocol/way-file.md`; the recipes' admission is jig's
(`jig/docs/design/domain/tasks/recipes.md`); the terminal's commands
are `../../client/ctl/ways.md`.

## 1. In one page

- **A start names a way, or takes its command's default** (2), from
  `temper ctl`. Without `.temper/ways.toml` a start runs as today, with
  no way, unless it names a stock way. The web and the TUI start as
  today.
- **Values in four layers** (3): the floor always holds; below it the
  work's own value wins over its way's, and its way's over the
  project's default.
- **Resolved once, at the start** (4): the way's file and `ways.toml`
  at the project's repository revision, or the stock's, through the
  layers, to the work's recipes: jig's templates and edges, and
  temper's parameters.
- **Charters** (5) by the project's names, or composed in place, all
  from the work's starting revision.
- **One record, made with the work** (6): jig keeps the recipes on the
  work's root, and every task the work starts is made from them along
  an edge.
- **The work's own rule** (7) joins the floor's wherever a change's
  criteria are computed, and only adds; a way's gates have identities of
  their own.
- **What reaches the requester** (8) is the work's classes.
- **Running work keeps its way** (9) until its requester moves it to the
  newest revision.
- **A standing role** (10) starts the ways its grant names and sets the
  values it gives, its grant lines of its own words; a way starting with
  a gathering it proposes to its person.

## 2. A start

- **The commands,** each taking `--way NAME` (`../../client/ctl/ways.md`):
  `temper ctl chat start` on a repository, `change start`, `goal start`
  and `milestone new`. A way fits a command by its `start` recipe: a
  conversation's agent for `chat start`, a change for `change start`, an
  agent in no conversation for `goal start`, a gathering for `milestone
  new`.
- **The ways offered:** where the project's repository revision holds
  `ways.toml` (`../forge/temper-dir.md`, 3), its `offer`, and no stock
  way; else the stock ways, Hand it over and Milestone
  (`../../protocol/way-file.md`, 8). A project with no home has nothing
  to read and is offered the stock ways.
- **The default,** for a start naming neither `--way` nor `--template`:
  with `ways.toml`, its `[default]` for the command, else the first
  offered way that fits; none fitting is refused, naming the command and
  the ways offered. Without `ways.toml`, the start runs as today, from
  its template, with no way; `change start`, which has no form of
  today's, takes Hand it over, the stock way that fits it.
- **`--template`** starts as today, with no way. With `--way` beside it,
  the start is refused.
- **Before a first good read** of a project with a home, or after its
  home changes until one, a start naming a way or taking a default one
  waits, saying why (`../../draft/ways-temper-dir.md`, 5): the engine
  answers it as unread, and the terminal waits and asks again
  (`../../client/ctl/tools-waiting.md`, 1). A start with `--template`
  goes on.
- **The web and the TUI** fill a template and send it, as today, and
  the work has no way until their pages change
  (`../../draft/ways.execution.md`, W14). Today's stock ways and their
  "Use this" keep writing the project's rules and classes
  (`../../protocol/configuration/settings.md`, 8).
- **Refusals, in order:** the party's own (a role, the project), as any
  start's; `--way` beside `--template`; unread, which waits; a way not
  offered, naming those offered; a way that doesn't fit, naming what its
  `start` is; a way that doesn't resolve (4); then jig's refusals of the
  creation, as any creation's (authority, funds, bounds).
- **The answer** names the work's root task, its way and its source,
  and each value the start set that was ignored (3).

## 3. Values in four layers

Below the floor, member by member, the most specific wins: the work's
own value, else its way's, else the project's default
(`../../draft/ways.md`, 5.1). Over the floor nothing wins: it is judged
as well, every time.

| Value | Floor | Project's default | Way | Work |
|---|---|---|---|---|
| CI, up to date, approvals | the covering rules (`../forge/change/gates.md`, 2) | `[defaults].landing` for `base` or `held`, else the stock's (`../../protocol/way-file.md`, 6) | a change's or branch's `landing` | a start's `--ci`, `--up-to-date` and `--approval`, for its landings into `base` |
| gates | the covering rules' gates | `[defaults].gates` for `base` or `held` | a change's or branch's `gates` | — |
| rules by path | the covering rules' sets | `[[defaults.rules]]`, which no layer lifts | — | — |
| what reaches the requester | the path sets' classes, the fixed waits | `[defaults.reaches]`, else kind 8's classes, else Agents review's | `[reaches]` | Always ask, a goal's |
| how questions travel | — | `[defaults].questions`, else kind 6's | a change's `questions` | the `change` tool's `questions` |
| the charter an agent runs by | a floor's review: kind 3's reviewer | — | a recipe's `executor` | the `change` tool's `producer` |
| models, efforts, speeds | the catalogue and the policy's models | the charter's | W6's | a start's `--model`, `--effort` and `--speed`, a tool's `llm` |
| budget, deadline, priority | the policy's ceilings, the parent's bounds | — | a recipe's | a start's flags, a tool's split, as today |
| what a task may start | the policy's delegation | — | `delegates`, `gathers` | — |
| when a task wakes | — | the charter's wake policy | `wakes` | — |

- **A value the work can't use is ignored and said:** a model, effort or
  speed the recipe's settings charter doesn't offer is dropped from the
  creation, and the start's or the tool's answer names it; the task runs
  by its charter's choice.
- **Left out is left to the layer below,** member by member: a
  `landing` naming `approvals` alone keeps the defaults' `ci`.
- **A budget is a request,** reserved at the task's own start against
  the live ceilings and funds, as a start's `--budget` is. A recipe with
  no budget takes the creation's, as today's creations give one.
- **Who sets the work's values:** its requester, at its start. A person
  may set any value the floor leaves free, lower than the way's
  included (the user, 2026-11-27). A standing role sets only what its
  grant gives (10).

## 4. Resolution

- **Its inputs:** the way's file and `ways.toml` from the project's
  repository revision's `files`, read by `../../protocol/way-file.md`, 7,
  or the stock way's file and the stock's defaults; the project's kinds
  6 and 8; the work's own values (3); the charters of the project's
  set at that revision (5); the work's person requester, the person who
  starts it or a standing role's person; and the deployment's forge
  connector.
- **Its output,** the work's recipes as jig keeps them
  (`jig/docs/design/domain/tasks/recipes.md`, 2):
  - the way's name; its source, ``acme/shop at 1a2b3c4d5e6f`` as a set's
    (`../agent/project-charters.md`, 4), or ``stock at
    temper-engine VERSION``; and its revision, the repository revision's
    `number`, 0 for the stock;
  - each recipe of the way's file, by its name: its template, its
    `delegates` and `gathers`, and temper's parameters (6).
- **A recipe's template:** an agent runs its charter (5), a change is
  the forge's change procedure, a gathering is jig's, and a person is
  the work's person requester. Its contract and labels, its flags as
  `../../protocol/way-file.md`, 3.2 derives them, a branch held as a
  goal's template holds one, its wakes, budget, deadline, priority and
  tracking are the recipe's through the layers.
- **Approvals that can be met:** each approval the layers leave a
  change's or a branch's landing is checked as a kind 2 rule's
  enforcing approval is when it is set
  (`../../protocol/configuration/settings-kinds.md`, 1), for the forges
  of the project's writable repositories: too few people of the role
  eligible refuses the start, naming the project, the forge, the role
  and the counts; a playground's forge refuses any enforcing approval.
  The same check holds at a move to the newest revision (9).
- **A way that doesn't resolve:** a file the revision took that no
  longer reads, which is the build's fault and logged; a charter the set
  lacks; an approval no one can sign. Each refuses the start by name.

## 5. Charters

- **By name,** a project's way's agent runs its project's charter file
  of that name, by the settings charter it or the recipe's `settings`
  names (`../../protocol/way-file.md`, 3.1); a stock way's agent runs
  the deployment's charter of that name. A way's agent never runs the
  stock's words in a project with `ways.toml`: the check before landing
  holds every charter a way names to its file (`../../protocol/way-file.md`,
  9).
- **Composed in place:** a recipe's `agent` table is one charter of the
  project's set at that revision, keyed by the way and the recipe, its
  instructions the named files' joined by two line feeds in order and
  its parts the listed files' instructions, each selected by its
  reasons; it runs by its `settings`, else its first file's. temper
  gives it with the set (`../agent/project-charters.md`, 4).
- **The work's set:** every task the work makes binds its charter from
  the project's set at the work's starting revision, not the newest
  (`jig/docs/design/domain/engine/project-charters.md`, 4), until the
  work moves (9).
- **A floor's review** is the deployment's reviewer, always
  (`../agent/project-charters.md`, 5); **a way's gate** runs its
  recipe's charter from the work's set (7).

## 6. The record, and what the work starts

- **One record, made with the work:** the start's creation carries the
  work's recipes, and jig keeps them on the work's root from the
  decision that makes it (`jig/docs/design/domain/tasks/recipes.md`,
  3). Only temper's engine gives recipes: no client's or agent's
  creation carries them.
- **temper's parameters,** stored with the recipes and read by temper
  alone, numbers and texts as a procedure's are, each text written in
  the way file's own form so every later build reads it
  (`../../protocol/way-file.md`, 7.1):
  - *the work's:* its classes (8), a `[reaches]` table written whole;
  - *a change's recipe, and an agent's that holds a branch:* a change
    text, what the change procedure takes for what it lands
    (`../forge/change/README.md`, 1): its `into`, its producer's charter,
    its questions route, and the work's own rule (7). The root copies it
    onto each change it makes from the recipe, as one parameter of the
    change's, in place of the producer's and the route's of today.
- **What the work starts is made from the record,** never from the way
  looked up again: the start's task from the `start` recipe; a goal a
  person adds to the work's gathering, from its `gathers` recipe; a task
  an agent starts with the `goal` tool, from the recipe its `delegates`
  names; a change it starts with the `change` tool, from its change
  recipe, the call's repository, branch, words and dependencies added.
  The creation's own values (3) go over the template's, and jig admits
  it only along an edge, within `at_most`, counting the creator's
  children of that recipe, live and ended
  (`jig/docs/design/domain/tasks/recipes.md`, 4).
- **The tools name a recipe:** `change` and `goal` take `recipe`, a
  name; left out, the one change recipe, or the one agent recipe, the
  caller's recipe `delegates`. None, or several, is refused, naming the
  recipes it may start (`../agent/tools-change.md`, 1;
  `../agent/tools-goal.md`, 1). In work of no way, `recipe` is refused.
- **A change's `into`:** `"parent"` is the branch the change's starter
  holds; `"base"`, the landing branch of the call's repository. A call
  naming another landing branch, or `branch: "mine"`, is refused in a
  way: the recipe says where it lands. A catch-up's `merge` stays the
  starter's (`../forge/updates.md`, 1).
- **Not a way's:** a task that can start nothing and holds nothing, an
  advisor (`../agent/tools-goal.md`, 1), is made in the work along no
  edge (`../../draft/ways-recipes.md`, 2). A change's producer, gates,
  repairs, resolutions and catch-ups, and a closer's change, are the
  procedure's, made from the change's parameters as today, and start
  nothing of the way's.

## 7. The work's own rule

- **A change of the work records its rule** from its parameters: its
  landing's `ci`, `up_to_date` and `approvals`, its gates, and the
  defaults' rules by path, each with what it adds. It is one more
  enforcing rule, covering that change alone, joined to the floor's
  covering rules wherever they are computed: the gates scheduled, the
  checks and reviews selected, the queue's and a turn's admission,
  requirements 5 and 6 at the merge, and the sign-offs counted
  (`../forge/change/gates.md`, 1 to 3; `../landing-turn.md`, 1).
- **It only adds:** rules combine as today, any refusal winning, else
  any wait; the work's rule adds a gate, a wait or an approval and
  removes none of the floor's (`../../draft/ways.md`, 5.4).
- **A way's gates have identities of their own:** each is the change's
  gate of its recipe's name, judged by that recipe's charter, its
  verdict counted for the work's rule alone; the floor's gates keep their
  numbers and count for the floor alone. A way's gate whose judge is a
  floor gate's, kind 3's reviewer at the deployment's words, is that
  gate: one review, counted for both, so Hand it over in a project
  without `ways.toml` reviews once.
- **The defaults' rules** add to a change touching one of their sets,
  its paths matched against the sets' patterns as kind 8's sets are,
  a comparison not known covering every set (`../forge/change/gates.md`,
  2). No way or piece of work lifts one.
- **A branch's landing,** a goal's held branch landing whole by its
  closer, takes its recipe's parameters: its `into`, its rule and its
  gates (`../forge/branches-closer.md`, 1).
- **Work of no way** has no rule of its own: its criteria are today's.

## 8. What reaches the requester

- **A decision in a piece of work** is judged by the work's classes, in
  place of the project's (`../forge/attention.md`, 5 and 6): the
  path sets' classes, the fixed waits and Always ask still apply, the
  strictest winning.
- **`decided`'s `under`** keeps each table's numbering: it names a path
  set's item by its number in the project's classes, as `settings
  project-classes` shows it, and a kind's item by its number in the
  work's. Where one number names an item with words of a set in the
  project's and one of the kind in the work's, the set's is used and the
  kind falls to its own item: one `under` narrows one subject.
- **Work of no way** is judged by the project's classes, as today.

## 9. Running work keeps its way

- **A change to a way reaches new work only:** a landing on the home
  repository moves the project's repository revision, and running work
  keeps its record. The floor's change reaches running work at its next
  step, as today.
- **Moving to the newest:** the work's requester may move it
  (`../../client/ctl/ways.md`): temper resolves the work's way at the
  project's newest revision, with the work's own values as it started,
  and jig replaces the work's recipes and set, refusing where the newest
  lacks a recipe a live task of the work was made from
  (`jig/docs/design/domain/tasks/recipes.md`, 5). It is refused, too,
  where the way is no longer offered, no longer fits its start, or
  doesn't resolve (4). Tasks made afterwards take the newest; those
  already made keep theirs.
- **Work started before ways** keeps running from what it stored, with
  no way, never matched to one after the fact.

## 10. Standing roles

From `../../draft/ways.md`, section 7 (`../../draft/ways.execution.md`,
W5).

- **A requester, as a person is:** a standing role starts work in a
  way, the role its requester (`../agent/standing.md`, 3): the work's
  questions reach it, and it decides or asks its person. It never signs
  off: an approval asks people on the forge.
- **Its grant** names the ways it may start and the work's values it may
  set, each freely or only to tighten. It is lines of the role's own
  spec's words (`../../protocol/way-file.md`, 7.2), written by whoever
  starts it (`../../client/ctl/tools-acts.md`, 1), and changed only by an
  amendment of that spec, which is a party's, its person's or a
  maintainer's: nothing above the role is a task, so no run widens it.
  A standing task whose requester is a task has no person and starts no
  way. A way's name authorizes its recipes as they resolve at each act, later
  revisions included: whatever lets a change land on the home
  repository decides what every grant naming the way allows from then
  on (`../../draft/ways-temper-dir.md`, 6).
- **Why its words, not its authority:** jig's authority holds no member
  of the application's, and its grants are a connector's kinds on
  resources, which every role of every project's policy would need
  before any person could give one. The words are the role's task's,
  given by whoever starts it, and in every run's brief, so the role
  reads what it may start, as a goal's `Asks: always` is its words'
  (`../../client/pages/goal.md`, 3).
- **The values it names:** `ci`, `up_to_date` and `approvals`, for the
  work's landings into `base` (3); `llm`, a change's models, efforts and
  speeds; `producer` and `questions`, a change's; `priority` and
  `deadline`. What it spends is its budget's, as today. **Tightening,**
  for the first three alone: `true` where the layers below give either,
  `false` only where they give `false`; approvals that keep each one the
  layers below ask, by role, with at least its people, adding any.
- **With no grant,** a role starts what a call naming no way starts, and
  sets no value: where the project's revision holds `ways.toml`, its
  `change` takes `change start`'s default way and its `goal` `goal
  start`'s; where it doesn't, its calls run as today.
- **Its start,** a `change` or `goal` call (`../agent/tools-change.md`,
  1; `../agent/tools-goal.md`, 1): `way` names the way; left out, the
  command's default where the project's revision holds `ways.toml`, else
  no way, as today. A change's way fits `change start`; a goal's, `goal
  start` or `milestone new` (2). The call's values are the work's own
  (3), resolved at the project's newest revision. `recipe` is refused: a
  role is in no work. **Its refusals, in order:** a grant that doesn't
  read, naming its line; `way` named with no grant; a value its grant
  doesn't give, naming it; unread (2); a way its grant doesn't name, the
  call's or the default, naming those it names that fit the command;
  then 2's from a way not offered on; then a value it may only tighten
  that loosens the layers below, naming both. Each says that the role
  asks its person, as for a decision outside its rules
  (`../agent/standing.md`, 3), or has them start the work.
- **A way starting with a gathering** is its person's to start: jig
  admits a gathering only as a party's root
  (`jig/docs/design/domain/tasks/gatherings.md`, 2). A role's `goal`
  naming one proposes it: the root resolves it as a start does, the
  role's person its person requester, and proposes the one-task batch,
  its recipes with it and its tasks to be the accepter's
  (`jig/docs/design/domain/tasks/proposals.md`, 5), its reason naming
  the way, its source and its revision, and how it is funded: the
  way's amount, or as allowed from the accepter's pool. It waits for the role's person,
  the requester above the role's tree, or past them for the policy's
  roles (`jig/docs/design/domain/tasks/proposals.md`, 3). Accepted, it
  is made as theirs and funded by them, its recipes kept on its root and
  its charters bound from the project's set at the acceptance, as any
  root's (`jig/docs/design/domain/tasks/recipes.md`, 3 and 6); its
  budget its recipe's, the layers' through the way, else as allowed from
  the accepter's pool at the acceptance, as `milestone new --as-allowed`
  gives, with no other figure or bound; the acceptance's answer says
  what was given (`jig/docs/design/domain/authority-budgets.md`, 1, the
  one proposal it lets give `AsAllowed`). The call's answer
  names the proposal; the role hears its decision as any proposal's.
- **Its delegation:** where the project's revision holds `ways.toml`, a
  role makes work with `change` and `goal` alone. Its `delegate`, or its
  `propose` of a batch, naming an agent that is no leaf
  (`jig/docs/design/domain/tasks/recipes.md`, 4) or the forge's change
  procedure, is refused, naming those tools. Its person tasks, its
  leaves and the procedures temper's tools make it (a follow,
  `../forge/follows.md`, 4) are made as today.
- **Its amendments:** an amendment a role makes of a task of a way's
  work sets a value only where its grant gives it: an LLM choice needs
  `llm`, a priority `priority`, a deadline `deadline`. One that sets
  another is refused, naming it and saying that its person may set it,
  or accept it proposed: a proposal is its accepter's to decide.
- **A way brings no standing role:** a way's file names none
  (`../../protocol/way-file.md`, 3), and a start starts none
  (`../../draft/ways.md`, 7.4). A project's roles are its own, started
  with `role start` (`../agent/standing.md`, 6).

## 11. Upgrades

- **No version moves.** jig's tasks family gains the work's recipes and
  each task's recipe, with their defaults
  (`jig/docs/design/domain/tasks/recipes.md`, 7); the change rows gain
  their rule and their gates' identities, defaulting to none; the
  clients' wire gains the start, the ways read and the move
  (`../../client/ctl/ways.md`), each a field or a request with its
  default (`../../protocol/wires.md`, 9).
- **A store an earlier build wrote** holds no recipes: its work reads as
  having no way and runs as before.
- **Each build talks to the one before:** a client of the build before
  sends no start of a way and reads no ways; a worker sees assembled
  text, as from any charter.
- **A role's grant** is words: a role an earlier build started holds
  none and runs as one with no grant (10); a build before this one reads
  the lines as words alone. The `change` and `goal` tools' new members
  move the host tools' version, and the engine answers the version
  before by its adapters, a call of it naming none
  (`../../protocol/wires.md`, 7). `role start` sends jig's create as
  before, its words carrying the lines, and a proposal's batch keeps
  its recipes in the store as jig's tasks family already holds them: no
  store layout and no client wire moves.
- **dev.fabrig.ai** needs no step by hand: fabrig's `.temper/` holds no
  `ways.toml`, so `temper ctl` starts run as today, its roles hold no
  grant and their calls naming no way run as today, and nothing starts
  a way there until fabrig writes its own
  (`../../draft/ways.execution.md`, section 2).

## 12. Testing

Focused, with fuzzy where it says; a world story crossing the root in
temper's world.

- **Starts:** each command with `--way`, with a default, without
  `ways.toml`, with `--template`, unread, not offered, not fitting, an
  approval no one can sign; the answer naming what was ignored.
- **Resolution:** every value of 3 at each layer, the most specific
  winning, left out falling through; the stock ways resolving to the
  templates and edges of their files. Fuzzy: any way the judgement takes
  resolves, and the same twice.
- **The record:** made with the root in one decision; a goal added to a
  milestone, a goal tool's task and a change tool's change made from
  their recipes; a creation along no edge, past `at_most` or naming a
  recipe no edge reaches, refused naming the way and the recipes.
- **The rule:** a way's approval holding a change the floor would land;
  a way's gate judged by its charter beside the floor's review; Hand it
  over in a stock project reviewed once; a default rule by path; a goal's
  branch landing by its recipe.
- **Reaches:** a decision in a way's work judged by its classes, the
  path sets still winning.
- **Moving and keeping:** a landed change to a way reaching new work
  alone; a move to the newest, and one refused for a missing recipe.
- **A story:** Hand it over and Milestone started from `temper ctl` in a
  project whose `.temper/` holds them, end to end over the fake forge;
  and the same project without `ways.toml` starting as today.
- **Roles,** in temper's engine world: a granted way started by `change`
  and by `goal`, and the default with none named; each refusal of 10 in
  its order; a value set freely, one tightened and one loosening
  refused; no grant starting the defaults and setting nothing; a stock
  way named in a project without `ways.toml`, and a call naming none
  there as today; another run's `way` refused. A role's `goal` naming
  Milestone proposed to its person, accepted as theirs with its recipes
  and a goal added along `gathers`, and rejected. Its `delegate` of an
  agent refused where `ways.toml` is, a person task and a follow made;
  its amendment of a work's LLM choice refused without `llm` and taken
  with it.

## 13. Later

- **Models in a way** (W6), **priority and
  deadline within the template's and policy's bounds** (W7), **gates'
  lenses, several approvals and `unless_only`** (W8), **the gallery**
  (W9), **sharing a landing** (W12), **a gathering's branch and
  catch-ups by way** (W13), **the pages** (W14).
- **A work's values amended** after its start, beyond the move to the
  newest revision.
- **A role's further acts** (10): adding a goal to its person's
  milestone; moving its work to the newest revision; a grant given or
  changed by a command of its own, beyond an amendment of the role's
  words; a proposal refused at its acceptance where the project's
  charters moved since it was made; pairing on a person's behalf
  (`../../draft/ways.md`, 7.1).
- **The stock floor for a new project** (`../../draft/ways.md`, 5.5):
  stock rule 1 without its review, and a pattern naming a repository's
  landing branch whatever its name. It waits, since it changes how a
  project without `ways.toml` lands.
