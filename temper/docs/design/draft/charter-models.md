# A charter's later runs and sub-agents

Draft, 2026-12-14, from the user's request of that day. It lets a charter's
settings say the two things only a way's recipe can say today: another model
choice for a task's later runs, and the models its sub-agents may use apart
from the order its main falls back through. It revises jig's
`jig/docs/design/domain/tasks/README.md`, 3 and
`jig/docs/design/domain/accounts-uses.md`, 1.3, where a task given no choice
takes one list from its charter, its first usable model its main and the
others its sub-agents'; and temper's `temper/docs/design/domain/ways/README.md`,
3, where a recipe naming only sub-agents or `later` fixes the charter's first
model as the task's main. It wins where they differ until its goals fold it
in. Reasons: `charter-models.notes.md`.

fabrig wants the stock ways, which name no models, and its model choices in
the deployment's live settings. Its goal way gives the goal agent Opus 5.5 at
`xhigh` on its first run, the designer, and at `high` on later runs, the
coordinator, through the recipe's `later`
(`temper/docs/design/protocol/way-file.md`, 3.1), and its ways name sub-agent
models of their own. A charter holds one ordered list, so it can't say either;
and a recipe that says them makes them the task's own choice, which never
falls back through the charter's order.

## 1. In one page

- **A charter's models in three parts** (2): its **order**, `model`,
  `alternatives` and `rest` as today, which a run's main is taken from; its
  **sub-agents**, `subagents`, the models its runs' sub-agents may use,
  where absent the order's others as today; and its **later**, `later`, an
  order and sub-agents of its own for every run after a task's first
  activation's.
- **Each falls back through usable accounts as the order does** (3): a
  run's main is the first of its phase's order an account can pay for, by
  jig's ladder; its sub-agents are its phase's, each kept where an account
  can pay for it and left out where none can.
- **A task's choice and a way's name members; what they leave is the
  charter's,** at each run (4). A choice that names a main for its first
  runs alone runs it on every run, as today; one that names only sub-agents
  keeps the charter's order, and its fallback, for its main.
- **A charter that resumes keeps its `later` and doesn't take it** (5), as
  a task's choice whose charter has come to resume doesn't.
- **Overlays, `settings show` and `apply`, the pages, `temper ctl` and the
  help** name the two new members as they name `model` and `alternatives`
  (6 to 9).
- **Stored as added fields with defaults** (10): no version moves, and every
  stored value keeps its meaning.
- **Each wake's room counts that wake's models** (11): the first wake the
  first phase's, the later wake the later's.
- **The stock** (12): charter 5 runs Opus 5.5 then GPT-6.2 Astra at `xhigh`
  first and at `high` later; charters 2 and 4 run GPT-6.2 Sol then Sonnet
  5.5 at `high`.

## 2. A charter's models

- **Its order:** `model`, then `alternatives`, each named once, then, with
  `rest`, every other model of the catalogue in number order, as jig resolves
  it today (`jig/docs/design/domain/engine/settings-catalogue.md`, 1). Only
  its name changes: the order is what a run's main falls back through (3),
  and no longer also its sub-agents' list where `subagents` is given.
- **Its sub-agents, `subagents`:** absent, the default, or a list of at most
  as many models as `alternatives` may hold, each named once, each with its
  effort and speed as a charter names any model.
  - *Absent:* a run's sub-agents are its phase's order but its main, as
    today.
  - *A list:* a run's sub-agents are those models, whatever its order holds.
    A model may be in both, at another effort or speed, each list's record
    its own. `rest` doesn't extend the list: a run whose task names no
    sub-agents of its own carries exactly those. An empty list gives none,
    so a sub-agent runs on its run's main alone.
  - A sub-agent called with no model runs on its run's main, as today
    (`smith/docs/design/domain/run.md`, 5.3).
- **Its later, `later`:** absent, the default, or `{ model, alternatives,
  subagents }`: the order and the sub-agents of every run after a task's
  first activation's, as a task's own `later`
  (`jig/docs/design/domain/tasks/README.md`, 3). Its `model` and
  `alternatives` are an order as the charter's are, and `rest` follows it
  too. Its `subagents` absent takes the charter's `subagents` where given,
  else its own order's others; so a charter naming its sub-agents once has
  them on every run.
- **A run's phase:** a run whose reasons hold `first`
  (`jig/docs/design/domain/tasks/messages.md`, 6) takes the **first
  phase**, the charter's order and sub-agents; so does a kept park's or a
  retry's run, whose reasons keep `first`. Any other run of a charter with
  a `later` whose runs don't resume takes the **later phase**. Without
  `later`, every run takes the first phase, as today.
- **Resolved as today, list by list:** each order is resolved by name in the
  catalogue, each model at the effort and speed it names for it, withdrawn
  ones dropped, then the rest within the bounds of the charter's resolution,
  each order on its own (`jig/docs/design/domain/engine/settings-catalogue.md`,
  1); so `rest` keeps an order whose named models are all withdrawn, and an
  order that resolves to no model is a *reference* fault naming it. A
  sub-agents list is resolved the same way without the rest, and one that
  resolves to none gives none. A change of any list's resolution is a
  change of the charter, making its next version.
- **A phase's named part** is its order's named models and its sub-agents
  list, each record as its list gives it: what a run of that phase carries
  of its models and what its wake's room counts (11). A model of the rest,
  or one only the other phase names, is beyond that phase's named part.
- **The models a charter offers** are every model its lists name, with the
  rest where it takes it, as one set: what a task's own choice is checked
  against, by model, effort and speed
  (`jig/docs/design/domain/tasks/README.md`, 3), and what the fleet needs of
  a host (`jig/docs/design/domain/hosts/charters.md`, 3). A choice's member
  that names no speed takes the charter's for its model in the run's phase's
  lists, its order first, else in the other phase's, else the model's
  default.

## 3. Falling back through accounts

- **A run's main,** where its task's choice leaves it, is taken from its
  phase's order by jig's ladder (`jig/docs/design/domain/accounts-uses.md`,
  1.3), unchanged but for the order it reads: the first of its kept
  account's provider; else the first with an account usable now; else the
  first with an account serving its payer; else the order's first, waiting.
  So a task keeps its account across its phases where its later order has a
  model of that provider: a goal that designed on Opus 5.5 `xhigh` with a
  Claude account coordinates on Opus 5.5 `high` with the same account, and
  one that designed on Astra coordinates on Astra. A later run whose main's
  provider is another chooses the account again, as a task's own `later`
  does (`jig/docs/design/domain/tasks/README.md`, 3). A main left to the
  charter is checked at each run as a task given no choice's is today,
  whatever else its choice names.
- **An account its creator names** (`jig/docs/design/domain/accounts-uses.md`,
  1.3, *Holding a new task to one account*), where the choice leaves the
  main, is the ladder's first step as a kept account is: each phase's main
  is the first of that phase's order the account can pay for, and a phase
  whose order has none waits, naming the account. So a goal held to a
  ChatGPT account designs and coordinates on Astra at each phase's effort.
  Its sub-agents are left as the choice leaves them.
- **A run's sub-agents** are its phase's, each of whose provider the run's
  check takes an account for, in their order; one with none is left out of
  that run's models, as a sub-agent's model is today
  (`jig/docs/design/domain/accounts-uses.md`, 1.3, *Its sub-agents*). None
  left leaves a run's sub-agents its main. A sub-agent the task's choice
  names beyond its run's phase's named part reaches the run through smith's
  `more` where the charter takes the rest and grants sub-agents
  (`jig/docs/design/domain/hosts/charters.md`, 3), and is otherwise left out
  of that run, as one with no account is.
- **Checked at a batch, an amendment, a move and a restore,** for each phase
  a run of the task can take (the later phase only where the charter has a
  `later`, or the choice one, and its runs don't resume): a member the
  choice names, as a named member is today; a main it leaves, by an
  authority that allows one model of that phase's order, else refused
  naming the order's first, as a task given no choice is today. A member a
  move or a restore finds named stays checked though its phase has become
  one no run takes, as today.
- **The task's document** shows what its next run would take, phase by phase
  (`jig/docs/design/client/domain/contract/documents.md`, 1): the later
  phase once its reasons hold no `first` and a later phase is taken, the
  first phase with the later beside it otherwise, as it shows a task's own
  `later` today, and none for a phase no account serving its payer can run.
  It marks each member its task leaves to its charter, since a member named
  can equal the charter's.

## 4. A task's choice and a way's, member by member

A run's models have four members: the first phase's main and sub-agents, and
the later phase's. A task's choice, its creator's, its template's or its
way's, names some of them; what it leaves is its charter's.

- **What a choice names is its own,** as today: a main it names is never
  moved and waits for an account of its provider, saying why; sub-agents it
  names are the run's, an empty list naming none.
- **What it leaves is the charter's at each run's check,** for the run's
  phase: a main through the charter's order (3), sub-agents the charter's
  with their own efforts and speeds. A task moved to the newest settings
  takes the newest charter's for what it leaves
  (`jig/docs/design/domain/engine/settings.md`, 4).
- **On a later run,** each member, main and sub-agents apart, is the
  choice's `later`'s where it names it, else the choice's own first
  member where it names that, else the charter's later phase's, which is
  its first phase's where it has no `later`:

  | The choice names | A first run takes | A later run takes |
  |---|---|---|
  | nothing | the charter's first phase | the charter's later phase |
  | a main | that main | that main |
  | sub-agents only | the charter's first order; those sub-agents | the charter's later order; those sub-agents |
  | a `later` main only | the charter's first phase | that main; the charter's later sub-agents |
  | a main and a `later` main | that main; sub-agents as named, else the charter's first | the `later`'s main; its sub-agents, else the choice's, else the charter's later |

  So a start's `--model` on a goal runs that model at the designer's and
  the coordinator's wakes alike, as it does today.
- **Left or empty:** a member left takes the charter's; a sub-agents list
  named empty is none. A choice that names no member and no account is no
  choice, stored as none. A stored choice names every member today, so its
  meaning is unchanged.
- **jig's form:** an LLM choice's `main` and `subagents`, and its `later`'s,
  are each optional, absent leaving the member to the charter. An
  amendment's choice is whole, as today: one naming nothing clears the
  task's, leaving every member to its charter, and an amendment giving no
  choice keeps it. A `later` on a charter that resumes is still refused as
  `Llm` with the fault `Charter` (`jig/docs/design/domain/tasks/README.md`,
  3), naming the `later`'s main, else its first sub-agent; a `later`
  naming nothing is no `later`. A template's choice
  (`jig/docs/design/protocol/configuration-templates.md`, 1) takes the same
  form, its JSON members optional.
- **A way's recipe** (`temper/docs/design/domain/ways/README.md`, 3) gives
  the task the members it names, as far as the catalogue, its settings
  charter and its authority allow them, and leaves the rest:
  - a recipe naming only `sub_agents` or `later` no longer fixes the
    charter's first model as the main;
  - `sub_agents = []` names none, and `sub_agents` absent leaves them, so
    the way file's reader tells the two apart, which it doesn't today;
  - what a deployment can't run is dropped and said, as today, and dropped
    is left to the charter: a list whose every model is dropped is left,
    not empty;
  - an `effort` or `speed` with no `model` names the charter's first model
    of that phase's order, at that effort or speed, as today, which names a
    main.

  The way file's *Absent* column (`temper/docs/design/protocol/way-file.md`,
  3.1) reads: `model`, the settings charter's order at each run;
  `sub_agents`, the settings charter's; `later`, by the table above.
- **The work's own over the way's** stays as it is: a start's `--model`
  replaces the recipe's main with its effort and speed, and the recipe's
  `sub_agents` and `later` stay. A start that names an account and no model
  leaves the main (3).
- **A change's roles stay whole.** The `change` tool's `llm`
  (`temper/docs/design/domain/agent/tools-change.md`, 1), and the choice a
  change keeps for its producer and gates, name a main and its sub-agents,
  as today: a recipe for a change's role that names any member is completed
  from the role's charter when the change starts, its main the order's
  first, as today. Its text form and the change's stored record don't move.

## 5. A charter that resumes

- **It keeps its `later` and doesn't take it:** every run of a charter whose
  runs resume takes the first phase, as a run of a task whose charter has
  come to resume takes its choice's first today
  (`jig/docs/design/domain/tasks/README.md`, 3). No settings check refuses a
  charter for holding both, so that an overlay naming `resume`, or a release
  whose charter gains a `later` under a deployment's `resume`, stops no
  start and refuses no change; and section 3's checks read no later phase
  for it.
- **Said where it's read:** `settings show` adds `later: not taken: its runs
  resume` (6), and the room judges both wakes on the first phase (11).
- **A task's own `later`** on such a charter is refused at its batch and
  amendment, and a way's is dropped and said by `way list`, as today
  (`temper/docs/design/client/ctl/ways.md`, 2).

## 6. Overlays, `settings show` and `apply`

- **An overlay** (`jig/docs/design/domain/engine/overlays.md`, 1) may name
  `subagents` and `later`, each replacing the default's whole; `null` names
  none, so `"later": null` leaves the charter one phase and `"subagents":
  null` its order's others. A member left out follows the default, so an
  overlay of `model` and `alternatives` alone changes the first phase's
  order and keeps the default's `later` (12).
- **The settings file** (`temper/docs/design/client/ctl/tools-acts.md`, 1):
  a charter's value takes `"subagents": [MODEL, ...]` and `"later":
  {"model": MODEL, "alternatives": [MODEL, ...], "subagents": [MODEL,
  ...]}`, each MODEL a model as `model` is, each absent for none. A
  refusal names its member by path, `charter.later.alternatives[0].effort`,
  as today's do. Files stacked in one call
  (`temper/docs/design/client/ctl/overlays.md`, 3) take the later file's
  `subagents` and `later` as they take any named member.
- **`settings show charter N`** (`temper/docs/design/client/ctl/overlays.md`,
  4) prints the value with its new members, marks them in `overlay
  replaces:` as any member, and adds section 5's line where it applies.
  `--json` carries them in `value` and `overlay`, `null` kept, so a member
  copied back is applied as shown.
- **The field rows** (`FIELDS`) gain `subagents` and `later` with its three
  members, and `alternatives` reads: after `model`, each once, the order a
  run's main falls back through, and its sub-agents' where `subagents` is
  absent. The generated `settings-fields` page follows.
- **Ask temper's `propose_settings`** takes the same form, through the same
  rows.
- **jig's engine configuration** (`jig/docs/design/protocol/configuration-engine.md`,
  1) names them by name: `"subagents": [NAME, ...]` and `"later":
  {"models": [NAME, ...], "subagents": [NAME, ...]}`, each absent for
  none, so the document of the build before reads the same.
- **The chat's link:** jig's link from one charter to another, which
  carries `model` and `alternatives` today but not `rest`, carries
  `subagents` and `later` with them; it applies where the target is a
  default or an overlay, the target's overlay over what it carries, and not
  where the target is set whole. temper links charter 17 to charter 2
  (`temper/docs/design/protocol/configuration/stock.md`, 3). Since charter
  17 resumes, only `subagents` reaches its runs.

## 7. The client's pages

- **A role's card** (`temper/docs/design/client/pages/settings.md`, 1;
  `temper/docs/design/domain/forge/change/branch-path.md`, 7): its *Model*
  fact names the model and effort a first run of it would take now for the
  reader, as today, saying so where no account runs it now, and a *Later
  runs* fact beside it names the later phase's where the charter has a
  `later` its runs take.
- **The Models tab** keeps sending a role's models to Ask temper; nothing
  on the pages edits a charter's models.
- **A task's page** keeps its *Model* fact, which names its next run's
  main from the task's document, so it follows the phase without a change
  of its own.
- **The composer and `me`** (`temper/docs/design/client/pages/chat/composer.md`,
  1) preview a template's first phase, as today, a template's choice with
  its left members resolved as a task's would be; the choice a creation
  sends stays the person's, never the preview.

## 8. `temper ctl`

- **`settings show`, `apply` and `propose`:** section 6.
- **`task show`** (`temper/docs/design/client/ctl/areas-accounts.md`, 1)
  prints the choice its next run takes, as today, and marks each member its
  task leaves to its charter `(charter N's)`, from the task's document (3).
- **`way list`** says what a deployment drops of a recipe's members, as
  today; a member a recipe leaves out needs no words.
- **A start's flags** keep their meaning (4).
- **`upgrade --check`,** `temper-box`'s and `temper-engine`'s, lists each
  overlay that replaces a charter's `model` or `alternatives` while the new
  default brings a `later` it will take, naming that `later`, and says where
  the charter resumes, so it won't be taken.

## 9. The help

- **`charter`:** its models are its order, its sub-agents and its later, a
  line each, with section 3's fallback in *What temper guarantees* and
  `subagents` and `later` among an overlay's members. The page is 10,768
  bytes of its 12,288.
- **`template` and `task`:** a choice's members, and what it leaves to its
  charter. `task` is at 12,281 bytes of its 12,288, so its change condenses
  it, losing no fact (`temper/docs/design/protocol/documentation.md`, 2.2).
- **`goal` and `chat`:** a start's `--model` runs on every run; a role's
  later runs take its charter's later where the start names no model.
- **Generated:** `settings-fields` from the rows, `way-file` from the way
  file's table.

## 10. Stored and sent forms

Every change adds fields with defaults or wraps a field in `option`, both
planned by derivation forward (`skein/docs/design/data/codec/layouts.md`, 2),
so no version moves and no written job or converter is needed (`CODING.md`,
1).

| Form | What it gains | A stored value reads |
|---|---|---|
| jig's settings store, `RunPolicy` | `subagents: option list 64 Model = none`, `later: option CharterLater = none`, both droppable; `record CharterLater { model: Model alternatives: list 64 Model subagents: option list 64 Model = none }` | no sub-agents list and no later: today's charter |
| jig's settings store, `Overlay` | `subagents` and `later`, each an `option` around an `option` of its charter member's type, `= none`, droppable: none follows the default, some none clears it, some value replaces it | follows the default, as today |
| a stored choice: a template's in the settings store; the tasks store's and its decided line; the people store's | `main` and `subagents` of the choice and of its `later` each wrapped in `option` | every member named: today's meaning, an empty list kept empty |
| jig's client wire: `Charter`, `Overlay`, `LlmChoice`, the task document's choice | as the store's, at the wire's own bounds; the document's choice marks which members its charter gave, `= none` for all named | — |
| jig's engine configuration | `subagents` and `later` by name, optional | absent |
| temper's settings file | section 6's members, optional | absent |
| smith's charter; temper's change record and the `change` tool's text | nothing: a run's charter carries its main and its phase's sub-agents (`jig/docs/design/domain/hosts/charters.md`, 3), and a change's roles stay whole (4) | — |

- **jig names no temper:** the members, their meaning and their checks are
  jig's (`jig/docs/design/domain/tasks/README.md`, 3;
  `jig/docs/design/domain/engine/settings-catalogue.md`, 1;
  `jig/docs/design/domain/engine/overlays.md`, 1;
  `jig/docs/design/protocol/configuration-engine.md`, 1); temper's stock,
  settings form, room and ways name them.
- **A run's stored size:** a charter's stored policy, with its later's
  records, stays within the journal's run bytes, checked as today
  (`jig/docs/design/domain/engine/overlays.md`, 2).
- **Going back:** the charter's and the overlay's added fields are marked
  droppable, so a build before this one keeps a store whose charters hold
  them, running those charters as one phase over their order; without the
  mark, Keep drops an added field only at its default, and the stock's
  charter 5 would stop a return at once. A choice's wrapped `option` planned
  back refuses a value holding none (`skein/docs/design/data/codec/layouts.md`,
  2), so a build before this one can't keep a store where a choice leaves a
  member (16).

## 11. Room

- **Each wake counts its phase's named part**
  (`temper/docs/design/domain/agent/room.md`, 4.3): the first wake the first
  phase's, the later wake the later phase's where the charter has a `later`
  and doesn't resume, else the first's. It counts every record of the
  phase's order and every record of its sub-agents list, a model in both
  counted in each, since a run may carry it as main and as a sub-agent;
  with smith's `more` where the charter takes the rest and grants
  sub-agents, as today. Today both wakes count one set.
- **What it bounds:** a run whose main and sub-agents are within its phase's
  named part, whether its charter's or its task's choice gave them. A main
  from beyond it, the rest's or the other phase's only, carries one record
  more, which its brief's floor takes, as a main from the rest does today
  (`temper/docs/design/domain/agent/room.md`, 4.3, *A main from beyond the
  named*); a sub-agent from beyond it reaches the run through `more` or is
  left out (3), so the count holds.
- **The rendered room** (`temper/docs/design/domain/agent/room.md`, 4.2):
  each wake's offer line names every model of its phase's named part.
- **A project's words** (`temper/docs/design/domain/agent/room.md`, 4.6) are
  judged on the same per-wake count.
- **jig's bound on a charter's encoded policy** counts every list, as it
  counts the order today, apart from either wake's.
- **A refusal** names the charter, the wake and both figures, as today
  (`temper/docs/design/domain/agent/room.md`, 4.5), so a later order too
  large for the later wake is refused naming the later wake.
- **The entrances** are today's
  (`temper/docs/design/domain/agent/room.md`, 4.1): a change of a model
  judges each charter whose lists name it.

## 12. The stock

| Charter | Order | Later | Sub-agents |
|---|---|---|---|
| 5, the goal's agent's | `claude-opus-5-5` `xhigh`, `gpt-6.2-astra` `xhigh`, then the rest | `claude-opus-5-5` `high`, `gpt-6.2-astra` `high`, then the rest | absent |
| 2, the implementer's, and 4, a reviewer's | `gpt-6.2-sol` `high`, `claude-sonnet-5-5` `high`, then the rest | absent | absent |
| 11, Ask temper's | unchanged: `claude-opus-5-5`, `gpt-6.2-astra` `high`, `gpt-6.2-sol`, the rest | absent | absent |
| every other | unchanged: `claude-opus-5-5`, `gpt-6.2-sol`, the rest | absent | absent |

Each model at `standard` speed. Charter 17 takes charter 2's by its link (6).
`temper/docs/design/protocol/configuration/stock.md`, 8 takes the table.

- **On one provider's account:** a Claude account alone runs goals on Opus
  5.5 and implementers and reviewers on Sonnet 5.5; a ChatGPT account alone
  runs goals on Astra and implementers and reviewers on Sol.
- **A release, as any default:** a deployment that kept charter 5 takes its
  `later` at its next start; running work keeps its revision
  (`temper/docs/design/protocol/configuration/stock.md`, 8). A deployment
  whose overlay replaces charter 5's `model` or `alternatives` takes the
  default's `later` for its later runs, so the release's notes name it and
  `upgrade --check` lists it (8).
- **fabrig, once this lands,** keeps its sub-agents as overlays of charters
  5 and 17 and its ways stock. That is its own settings and `.temper/`
  change, not a goal here.

## 13. Checking each part

- **The phases (jig):** a world where a task given no choice runs its first
  activation on charter 5's first order and its next on the later order,
  each through the ladder: a Claude account kept moves Opus `xhigh` to Opus
  `high`; an OpenAI account alone runs Astra at each; a later order naming
  no model of the kept provider chooses again. A kept park and a retry
  keep the first phase; the idle wake after them takes the later.
- **Sub-agents (jig):** a run's charter carries its phase's `subagents`, one
  with no account left out; an empty list carries none; absent carries the
  order's others, as today's tests hold; a task's sub-agent beyond its
  phase's named part reaches it through `more`, or is left out without the
  rest.
- **Members (jig):** each row of section 4's table, at a batch, an
  amendment, a move and a restore; an amendment naming nothing clears; an
  account named with the main left holds each phase to that account; a
  phase's order the authority allows none of refuses, naming its first.
- **Resuming (jig):** a charter that resumes with a `later` is admitted, its
  runs take the first phase, and no check reads its later order.
- **Forms (jig):** an overlay in each of its three states for each member; a
  default whose `later` changes under an overlay makes the release's
  revision; each store and wire family's drift test; a value of the
  previous layout read whole, an empty sub-agents list kept empty; and
  going back: a charter with a `later` kept, its `later` dropped, and a
  choice leaving a member refused.
- **Settings form (temper):** a charter with both members round-trips
  through `apply` and `show --json`, `null` included; each refusal's path;
  stacked files.
- **Room (temper):** at the bound, a charter whose later order passes the
  later wake's allowance is refused naming the later wake; one with a model
  in both its order and its sub-agents counts both records; one that
  resumes is judged on its first phase only.
- **Ways (temper):** a recipe naming only `sub_agents` makes a task whose
  main falls back through the charter's order; `sub_agents = []` gives
  none; a recipe naming a model runs it on every run; a change's roles keep
  whole choices.
- **Stock (temper):** the stock test holds section 12's table; the room and
  the settings check pass on every stock charter.

## 14. Goals

Each keeps to one tree, and a jig goal carries only the edits to temper's
lines that name what it changes, each in a field's name, type path or value
(`CODING.md`, 1), so that temper builds and behaves as before.

1. **jig: a charter's sub-agents and later.** Sections 2, 3, 5, 6's overlay,
   configuration and link, 10's charter rows, and the run's check: the
   members, their resolution, the ladder per phase, the run's sub-agents,
   the document, and the bound on a charter's policy. temper's settings
   form can't set them until goal 3, so no temper deployment meets one
   before its room counts it. Its design:
   `jig/docs/design/domain/tasks/README.md`, 3, which is at 47.8 KB and so
   splits its LLM choice into a document of its own first (`DESIGN.md`, 5);
   `jig/docs/design/domain/accounts-uses.md`, 1.3;
   `jig/docs/design/domain/engine/settings-catalogue.md`, 1;
   `jig/docs/design/domain/engine/overlays.md`, 1;
   `jig/docs/design/domain/hosts/charters.md`, 3;
   `jig/docs/design/protocol/configuration-engine.md`, 1.
2. **jig: a choice that leaves members.** After 1. Section 4's jig form, the
   creator's account (3), its checks, the document's marks, and 10's choice
   rows; temper names every member, as today.
3. **temper: settings, room and stock.** After 1. Section 6's settings
   file, rows, `show` and `upgrade --check`, 7's role card, 9's `charter`,
   11 and 12; the room per wake lands with the settings form or before it.
4. **temper: ways and tasks by member.** After 2 and 3. Section 4's ways,
   starts and change roles, 7's composer, 8's `task show`, 9's other pages;
   `temper/docs/design/domain/ways/README.md`, 3, which is at 49 KB and so
   splits first, and `temper/docs/design/protocol/way-file.md`, 3.1.

## 15. Later

- A choice per kind of wake, if two phases prove too coarse
  (`temper/docs/design/draft/per-wake.md`, 5).
- `rest` for a charter's named sub-agents, if a deployment asks for them.
- A change's roles by member, if a change's producer needs its charter's
  fallback.
- The link between charters in jig's design: today only its code says what
  it carries (`charter-models.notes.md`, N3).

## 16. Open questions

- **Member by member, or whole?** Section 4 lets a task's choice leave
  members to its charter, so a recipe naming only sub-agents keeps the
  charter's fallback for its main, and a start's `--model` keeps the
  charter's sub-agents. It takes goal 2 and a wrapped field in each stored
  choice. The other way keeps a choice whole and completes a recipe's at
  its creation from the charter's members, fixing its main as today: no
  goal 2, but a way that names any model loses the charter's fallback.
  Recommended: member by member, since live settings reach every member a
  task didn't choose.
- **The stock's implementers and reviewers.** The request has charters 2
  and 4 on Sol then Sonnet "as stock already has"; the stock has Opus 5.5,
  Sol, then the rest. Charter 17 takes charter 2's models by its link, which
  copies `model` and `alternatives` (`charter-models.notes.md`, N3), so the
  chat would move with them. Recommended: section 12's table, the chat
  following charter 2 as it does today.
- **Going back past this build** (10): once a task's choice leaves a member,
  the build before can't open the store. Recommended: accept it, as every
  wrapped `option` costs, with the charter's fields droppable so that the
  stock's own `later` doesn't block a return.
- **A charter that resumes with a `later`:** kept and not taken (5), or
  refused by the settings check? Recommended: kept, since a refusal would
  stop a start whose release adds a `later` under a deployment's `resume`.
- **`rest` and named sub-agents:** a named list is exact for a run its task
  gives no sub-agents (2). Recommended: exact, since a person naming
  sub-agents names what they may use.
- **A role's *Later runs* fact** (7). Recommended: shown beside *Model*
  only where the charter's later is taken, so a person sees why a goal's
  later runs differ.
- **An overlay of charter 5's order meets the new `later`** (12).
  Recommended: it takes the default's `later`, named by the release's notes
  and `upgrade --check`, as an overlay follows every default it doesn't
  name.
