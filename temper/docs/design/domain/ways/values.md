# A way's values in four layers

A way's values below the floor, member by member: the work's own, its
way's and the project's default, and how each resolves at a creation.
The ways design in one page is `README.md`.

## 1. Values in four layers

Below the floor, member by member, the most specific wins: the work's
own value, else its way's, else the project's default
(`../../draft/ways.md`, 5.1). Over the floor nothing wins: it is judged
as well, every time.

| Value | Floor | Project's default | Way | Work |
|---|---|---|---|---|
| CI, up to date, approvals | the covering rules (`../forge/change/gates.md`, 2) | `[defaults].landing` for `base` or `held`, else the stock's (`../../protocol/ways-toml.md`, 1) | a change's or branch's `landing` | a start's `--ci`, `--up-to-date` and `--approval`, for its landings into `base` |
| gates | the covering rules' gates | `[defaults].gates` for `base` or `held` | a change's or branch's `gates` | — |
| rules by path | the covering rules' sets | `[[defaults.rules]]`, which no layer lifts | — | — |
| what reaches the requester | `.temper/`'s path sets' classes, the fixed waits | `[defaults.reaches]`, else the stock classes | `[reaches]` | Always ask, a goal's |
| the charter an agent runs by | a floor's review: kind 3's reviewer | — | a recipe's `executor` | the `change` tool's `producer` |
| models, efforts, speeds | the catalogue and the policy's models | the charter's | a recipe's executor (`../../protocol/way-file.md`, 3.1) | a start's `--model`, `--effort` and `--speed`; the `change` tool's `llm` |
| budget | the policy's ceilings, the parent's bounds | — | a recipe's | a start's flags, a tool's split, as today |
| deadline | the deadline the task must fit under: its parent's, its role's, the project's and the deployment's ceilings | the project's template of the recipe's shape | a recipe's `deadline` | a start's `--deadline` or `--no-deadline`, for its start recipe |
| priority | a priority only where the task is tracked, or a change's own | the project's template of the recipe's shape | a recipe's `priority` | a start's `--priority`, for its start recipe |
| sharing a landing | the project's `by`, `batch` and `landing_members` | `[defaults].combine`, else the stock's (`../landing-share.md`, 4) | a change's or branch's `share` | — |
| what a task may start | the policy's delegation | — | `delegates`, `gathers` | — |
| when a task wakes | — | the charter's wake policy | `wakes` | — |

- **A way's models, at each creation, member by member**
  (`../../draft/ways-recipes.md`, 2; `../../draft/archive/charter-models.md`,
  4): a run's models have four members, the first phase's main and
  sub-agents and the later phase's. A task made from an agent recipe
  takes the members the recipe names, the work's own over them (below),
  as far as the catalogue, its settings charter at the newest settings
  and its authority allow them at that creation (jig's
  `domain/tasks/README.md`, 3), and leaves the rest to its charter at
  each run's check (jig's `domain/tasks/models.md`, 1): a main left
  through the charter's order and usable accounts, sub-agents left the
  charter's. So a recipe naming only `sub_agents` or `later` fixes no
  main. `sub_agents = []` names none and `sub_agents` absent leaves
  them (`../../protocol/way-file.md`, 3.1). An `effort` or `speed` with
  no `model` names the settings charter's first model of that phase's
  order at that effort or speed, which names a main; in `later`, the
  first of the charter's later order where it has one, else its first.
  On a later run each member is `later`'s where it names it, else the
  recipe's first where it names that, else the charter's later phase's.
- **Dropped is left:** what none of the three allows is dropped, part by
  part, and left to the charter: a model with its effort and speed; an
  effort or a speed alone, its model kept; a sub-agent's model, a list
  whose every model is dropped being left, not empty; `later` whole on a
  charter that resumes, and of a `later` group, the members dropped. A
  choice that keeps no member and no account is none, so a way runs on
  any deployment and no task is refused for a way's model.
- **A change's roles stay whole:** a change's producer and gates take
  their recipes' models once, when the change starts, as the `change`
  tool's roles are taken (`README.md`, 6), each dropped as above; a role
  whose recipe keeps any member is completed from the role's settings
  charter, a main left its order's first, sub-agents left none, and no
  `later`, since a change's role choice names a main and its sub-agents
  (`../agent/tools-change.md`, 1).
- **Said by `way list`:** what this deployment drops of each offered
  way's models, at the project's newest revision, the catalogue and
  each recipe's settings charter as they stand (`../../client/ctl/ways.md`,
  2). A creation doesn't repeat it: its answer names only what the work
  set itself.
- **The work's own over the way's, member by member:** a start's
  `--model` replaces the start recipe's model with its effort and speed;
  its `--effort` and `--speed` replace the recipe's own; the recipe's
  `sub_agents` and `later` stay. A start that names an account and no
  model leaves the main as the recipe leaves it: the account is the
  first step of each run's ladder (`../../draft/archive/charter-models.md`, 3),
  kept where the start's offer serves it for some model of the settings
  charter's first order, else ignored and said. A choice a start gives
  whole in jig's form, and a role the `change` tool's `llm` names,
  replace the recipe's whole.
- **A value the work sets that it can't use is ignored and said:** a
  model, effort or speed the start names that the recipe's settings
  charter doesn't offer is dropped, and the start's answer names it; a
  role of the `change` tool's `llm` its charter or authority refuses is
  dropped, and the tool's answer names it (`../agent/tools-change.md`,
  1). What is dropped falls to the way's, then the charter's.
- **Left out is left to the layer below,** member by member: a
  `landing` naming `approvals` alone keeps the defaults' `ci`.
- **A budget is a request,** reserved at the task's own start against
  the live ceilings and funds, as a start's `--budget` is. A recipe with
  no budget takes the creation's, as today's creations give one.
- **The project's template of a recipe's shape** gives the deadline and
  the priority its recipe leaves out: template 1, the chat, for an agent
  in a conversation; 8, the milestone, for a gathering; 2, the goal, for
  any other recipe; each as the project's merged templates serve it, its
  policy's override applied (`jig/docs/design/protocol/configuration-templates.md`,
  1), at the start, as the work's other inputs are (`README.md`, 4).
  Its deadline is none, a span from the task's start, or given, the
  creator's; its priority is the template's where the template is
  tracked, else the goal template's. A written value wins, and a start's flag wins over
  its start recipe's. With no policy override, a recipe left out
  resolves as it does without this row: the goal template's given
  deadline, the creator's, and its default priority. The template is a
  default and never a limit: a written value, or a start's, more
  urgent or later than its template's is judged by the floor alone (the
  milestone's owner, 2026-11-29).
- **A deadline within its bound,** for every creation made from the
  record (`README.md`, 6): a start's root, a milestone's goal, a `goal`
  or `change` tool's task. The bound is the deadline jig judges the creation against
  (`jig/docs/design/domain/authority.md`, 5): the creating offer's, the
  person's role within the project's and the deployment's ceilings, for
  a start's root; the parent task's for a `goal` or `change` tool's task;
  and for a milestone's goal, the earlier of the milestone's deadline
  and that of the starting person's creating offer, both of which jig
  checks (`jig/docs/design/domain/authority-checks.md`, 1.4).
  The creation's deadline is the start's `--deadline` on its start
  recipe, which still wins, else its recipe's through the layers: a span
  counted from now, a wall, or none. One
  later than the bound, or none under a bound, is refused before jig in
  temper's words, never cut to the bound (the milestone's owner,
  2026-11-29), naming the way, the recipe, the deadline asked, the bound
  and the remedy, each time in UTC to the second:
  ``deadline: way `deliver`'s `goal` asks 2026-12-02T00:00:00Z, later than 2026-12-01T00:00:00Z, the latest your role allows; start it with --deadline no later than that``,
  or under a task
  ``deadline: way `deliver`'s `review` asks no deadline, later than 2026-12-01T00:00:00Z, when task 41 ends; its recipe's deadline must end by then``.
  A given deadline, the creator's, takes the bound and always fits; no
  bound fits any deadline. jig still judges every creation.
- **A priority only where the task is tracked:** a gathering is
  tracked, as template 8 is (`../milestones.md`, 2); an agent or a
  person is tracked as its recipe's `tracked` says or derives
  (`../../protocol/way-file.md`, 3.2); a change is not. A recipe's
  `priority` on an agent or a person that isn't tracked is a fault of
  its file, and a start's `--priority` whose start recipe is one is
  refused (`README.md`, 2), not ignored: no deployment makes it apply. jig bounds no
  priority at a creation, so a way's is any number, as a start's
  `--priority` is; reordering live goals stays a maintainer's
  (`jig/docs/design/domain/people/acts.md`, 1).
- **A change's own priority** (`../../draft/ways-recipes.md`, 3): a
  change recipe's `priority`, or a start's `--priority` where the change
  is the start recipe, the start's winning, is the change's place in its
  queue (`../forge/queues.md`) in place of its goal's. It is temper's
  alone, never jig's, since a change isn't tracked; it is fixed when the
  change starts, and a goal's priority moving later moves it no more. A
  change with neither follows its goal's, as a change of no way does,
  and so does a branch's landing, whose holder's `priority` is its
  goal's own (`../../protocol/way-file.md`, 4.2).
- **Who sets the work's values:** its requester, at its start. A person
  may set any value the floor leaves free, lower than the way's
  included (the user, 2026-11-27). A standing role sets only what its
  grant gives (`roles.md`, 1).
