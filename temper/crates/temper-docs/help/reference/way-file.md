# A way's parts

Kind: reference

Read the keys and values for way files, project defaults and standing roles' grants.

Keep project ways in `.temper/ways/NAME.toml`, their charters in `.temper/charters/NAME.md` and offers in `.temper/ways.toml`.
A way and `ways.toml` are TOML files of at most 65,536 bytes each. A way takes its name from its file stem.
A name is 1 to 32 lowercase ASCII letters, digits or hyphens, starting with a letter. For examples, read temper help way-gallery.

The work's own value wins over the way, then project defaults apply member by member. The floor always applies.
A start can set its own CI, up-to-date and approval requirements for landings into `base`. Covering rules still add their requirements and gates.
A goal's Always ask can replace `reaches`. Fixed waits and path-set classes still apply.
Floor reviews use the project's reviewer.
A change made by a task relays its producer's questions to that task. Way files and project defaults do not set the route.
A start or the change tool can set models. The catalogue, settings charter and authority limit the choice at creation.
The file reader accepts model choices by their form. When work starts, choices the deployment cannot use fall back to the charter's.

## A way's file

### `format`

Select the file format.

Form: Integer; this build reads `1`.
If omitted: `1`.

### `headline`

Name the way for people.

Form: 1 to 120 bytes of text with no control character.
If omitted: Required.

### `line`

Say what the way does.

Form: 1 to 160 bytes of text with no control character.
If omitted: No line.

### `start`

Start this recipe when work takes the way.

Form: A name in `tasks`.
If omitted: Required.

### `tasks`

Define the way's recipes; delegation and gathering may reach at most four levels from `start`.

Form: 1 to 8 named recipe tables.
If omitted: Required.

### `reaches`

Choose what reaches the requester.

Form: A reaches table, taken whole.
If omitted: The project default.

### `takes`

Choose what the way's start takes from a chat's offer.

Form: An array of distinct offer inputs; `diff` is alone on a handed change and never combines with `branch`.
If omitted: Not a chat exit.

## The values of `takes`

### `diff`

Land code from Accept, Save or `work start --from`. A delegate exit uses the first landing exit in `offer` order before its work starts.

Form: Alone on a way starting with a handed change into `base`; otherwise with `words`, `documents` or both, and `offer` must name a landing exit.
If omitted: Do not land the handed-in code.

### `branch`

Start the way's branch at the offered commit.

Form: On a start holding a branch.
If omitted: Do not start a branch at the offered commit.

### `words`

Use the offer's title and body as the request.

Form: On any start.
If omitted: The offer's title alone.

### `documents`

Start the agent's or each gathered goal's documents at their offered commit; a change's agents read them read-only.

Form: On an agent, a gathering or a change an agent produces.
If omitted: Do not take the chat's documents.

## A recipe in `[tasks.NAME]`

### `executor`

For every recipe. Choose who or what carries out the recipe.

Form: `change`, `gathering`, `person` or an agent table.
If omitted: Required.

### `contract`

For an agent or a person. Choose the form of the result.

Form: `report`, `verdict` or `change`; for a person, only `report` or `verdict`.
If omitted: An agent's `report` or a person's `verdict`.

### `doing`

For an agent or a person. Show this word while the task runs.

Form: 1 to 14 bytes of UTF-8 with no ASCII uppercase letter or control character.
If omitted: The generic running state.

### `labels`

For a person's verdict. Give the person the verdicts they can return.

Form: 1 to 8 distinct names.
If omitted: `["approve", "request-changes"]`.

### `holds`

For an agent or a gathering. A branch holder is tracked and not a conversation. Only `[chat]` holds a copy.

Form: `["branch"]` or `[]`.
If omitted: `[]`.

### `conversation`

For an agent. Open a conversation. It ends by result for a copy holder, or by the requester otherwise.

Form: Boolean.
If omitted: `false`.

### `delegates`

For an agent. Allow starts named here, within what policy allows.

Form: A table of up to 8 recipes of this way, not a producer or gate.
If omitted: No delegation.

### `wakes`

For an agent. Choose when to wake the agent.

Form: Distinct names from `results`, `questions`, `news`, `words` and `timers`.
If omitted: The charter's wake policy.

### `budget`

For every recipe. Ask for funds at the task's start, within policy and parent limits. A start flag or tool split can set the work's value.

Form: A nonnegative amount in the deployment's unit, up to 184,467,440,737,095,516.15 with at most two decimals.
If omitted: The creation's budget.

### `deadline`

For every recipe. Set a deadline within the applicable ceilings. A start can set its own deadline.

Form: 60 to 31,536,000 whole seconds from the task's start.
If omitted: The project's template for this kind of work.

### `priority`

For a tracked agent or person, or a gathering. Order tracked work. A start can set its own priority.

Form: Integer from 0 to 4,294,967,295.
If omitted: The project's template for this kind of work.

### `tracked`

For an agent or a person. Track the work and give it a priority.

Form: Boolean.
If omitted: `true` for an agent holding a branch; `false` otherwise.

### `lens`

For an agent with a verdict named as a gate. Say what the review judges by.

Form: 1 to 120 bytes of text with no control character.
If omitted: No lens.

### `advisory`

For an agent with a verdict named as a gate. Let the gate advise without blocking landing.

Form: Boolean.
If omitted: `false`.

### `freshness`

For an agent with a verdict named as a gate. Count a verdict at the head it judged, or also across clean updates from the landing branch.

Form: `exact` or `clean`.
If omitted: `clean`.

### `max_verdicts`

For an agent with a verdict named as a gate. Limit verdicts for a blocking review used only on agent-produced changes.

Form: Whole number from 1 to 4,294,967,295.
If omitted: Uncapped.

### `gathers`

For a gathering. Choose what the gathering starts. If the gathering holds a branch, its child must land into it (`into = "parent"`).

Form: A recipe of this way, not a producer or gate.
If omitted: Required.

## A change recipe

### `into`

Land into the repository's landing branch or into the starting task's held branch.

Form: `base` or `parent`.
If omitted: `base`.

### `producer`

Choose who produces the change. A copy's offered change uses `handed` and lands into `base`. The change tool can set an agent producer.

Form: `handed` or an agent recipe of this way with `contract = "change"` and no `later` choice.
If omitted: Required.

### `gates`

Choose reviews for this landing; `[]` adds none. Covering rules still apply.

Form: Up to 8 distinct names of agent recipes of this way with `contract = "verdict"`.
If omitted: The defaults' gates for `into`.

### `landing`

Set landing requirements member by member.

Form: A landing table.
If omitted: The defaults' landing requirements for `into`.

### `priority`

Set the change's own place in its queue. A start can set its own priority for the starting change.

Form: Integer from 0 to 4,294,967,295.
If omitted: The goal's priority.

### `share`

Narrow how this landing shares a turn. The project's `batch`, `landing_members` and `by` still apply.

Form: A nonempty share table.
If omitted: The landing uses the project's packing.

## An agent or gathering recipe holding a branch

### `lands`

Land the held branch as one landing.

Form: `whole`.
If omitted: `whole`.

### `into`

Land into the repository's landing branch or into the starting task's held branch.

Form: `base` or `parent`; `base` only for a gathering.
If omitted: `base`.

### `gates`

Choose reviews for this landing; `[]` adds none. Covering rules still apply.

Form: Up to 8 distinct names of agent recipes of this way with `contract = "verdict"`.
If omitted: The defaults' gates for `into`.

### `landing`

Set landing requirements member by member.

Form: A landing table.
If omitted: The defaults' landing requirements for `into`.

### `share`

Narrow how this landing shares a turn. The project's `batch`, `landing_members` and `by` still apply.

Form: A nonempty share table.
If omitted: The landing uses the project's packing.

### `catch_up`

Catch up when the holder or its closer asks, or automatically after each landing into the branch's base. Set only in the branch's recipe.

Form: `when-needed` or `after-each-landing`.
If omitted: `when-needed`.

## A `delegates` entry

### `at_most`

Limit the number of starts for this delegated recipe.

Form: Integer from 0 to 4,294,967,295.
If omitted: No recipe limit on starts.

## An agent's `executor`

An effort or speed without a model names the first model of the phase's order.

### `agent`

Name the agent's words; a project's way uses charter files in its repository.

Form: A charter name or a table composing charter files.
If omitted: Required.

### `settings`

Choose whose settings the agent runs by.

Form: A charter name offered by the deployment.
If omitted: The named charter's settings, or the composition's first file's settings.

### `model`

Name a catalogue model for the run.

Form: 1 to 128 bytes of text with no control character.
If omitted: The settings charter's order at each run.

### `effort`

Choose how much effort the model uses.

Form: 1 to 32 bytes of text with no control character.
If omitted: The charter's effort for the model, then the model's default.

### `speed`

Choose a model speed or `standard`.

Form: 1 to 32 bytes of text with no colon or control character.
If omitted: The charter's speed for the model, then the model's default, then `standard`.

### `sub_agents`

Name models the run's sub-agents may use.

Form: Up to 8 model tables, no model twice.
If omitted: The settings charter's sub-agents at each run; `[]` names none.

### `later`

Choose models for runs after the first activation.

Form: A model choice table; not for a producer or gate.
If omitted: Each member the recipe's first, else the charter's later phase.

## A producer's or gate's model keys

The role's choice is completed at change start if the recipe names any model member.

### `model`

Name a catalogue model for the run.

Form: 1 to 128 bytes of text with no control character.
If omitted: The settings charter's first model.

### `effort`

Choose how much effort the model uses.

Form: 1 to 32 bytes of text with no control character.
If omitted: The charter's effort for the model, then the model's default.

### `speed`

Choose a model speed or `standard`.

Form: 1 to 32 bytes of text with no colon or control character.
If omitted: The charter's speed for the model, then the model's default, then `standard`.

### `sub_agents`

Name models the run's sub-agents may use.

Form: Up to 8 model tables, no model twice.
If omitted: No sub-agents.

## An `executor.agent` table

### `instructions`

Join the files' instructions in the order given.

Form: 1 to 8 charter file names.
If omitted: Required.

### `parts`

Add instructions selected by the reasons for a run.

Form: Up to 16 part tables.
If omitted: No parts.

## A charter `parts` entry

Activation reasons: `first`, `question`, `question_answered`, `question_ended`, `question_owed`, `escalation`, `proposal`, `person_stalled`, `result`, `notice`, `nothing_awaited`, `news`, `timer`, `words`, `cadence`.

### `on`

Select these instructions when a run has one of these reasons.

Form: One or more distinct names from the activation reasons above.
If omitted: Required.

### `file`

Take this part's instructions from the file.

Form: A charter file name.
If omitted: Required.

## A `later` choice

### `model`

Name a catalogue model for the run.

Form: 1 to 128 bytes of text with no control character.
If omitted: The settings charter's order at each run.

### `effort`

Choose how much effort the model uses.

Form: 1 to 32 bytes of text with no control character.
If omitted: The charter's effort for the model, then the model's default.

### `speed`

Choose a model speed or `standard`.

Form: 1 to 32 bytes of text with no colon or control character.
If omitted: The charter's speed for the model, then the model's default, then `standard`.

### `sub_agents`

Name models the run's sub-agents may use.

Form: Up to 8 model tables, no model twice.
If omitted: The settings charter's sub-agents at each run; `[]` names none.

## A `sub_agents` entry

### `model`

Name a catalogue model for the run.

Form: 1 to 128 bytes of text with no control character.
If omitted: Required.

### `effort`

Choose how much effort the model uses.

Form: 1 to 32 bytes of text with no control character.
If omitted: Use the model's default effort.

### `speed`

Choose a model speed or `standard`.

Form: 1 to 32 bytes of text with no colon or control character.
If omitted: Use the model's default speed or `standard`.

## A `landing` table

### `ci`

Require passing CI to land.

Form: Boolean.
If omitted: Use the layer below.

### `up_to_date`

Require the head to include the landing branch before landing.

Form: Boolean.
If omitted: Use the layer below.

### `approvals`

Require approvals by people on the forge. An agent's verdict does not count.

Form: Up to 4 approval tables, no role twice.
If omitted: Use the layer below.

## An `approvals` entry

### `role`

Choose whose approvals count.

Form: `owner` (role 0) or a role number from 0 to 4,294,967,295.
If omitted: Required.

### `people`

Set how many distinct people must approve.

Form: Integer from 1 to 16.
If omitted: Required.

### `freshness`

Count an approval at the head it approved, or also across clean updates from the landing branch.

Form: `exact` or `clean`.
If omitted: `clean`.

## A `share` table

For landings by turn. A landing into a held branch takes one change, so only `combine` applies there.

### `alone`

Land on its own when `true`. Do not set `with` or `at_most` alongside `true`.

Form: Boolean.
If omitted: `false`.

### `with`

Share a landing only with changes of these ways. List this way explicitly to share with it.

Form: 1 to 16 distinct names of way files in the tree.
If omitted: Any way, or no way.

### `at_most`

Limit the number of changes that may share this landing.

Form: Integer from 1 to 65,535.
If omitted: The project's `batch`.

### `combine`

Choose how this change's prefix is made.

Form: `merge` or `squash`.
If omitted: The train's `combine`.

## A `reaches` table

### `wording`

Classify wording choices.

Form: `decide`, `ask` or `must-ask`.
If omitted: `must-ask` in a written table.

### `retry`

Classify retries.

Form: `decide`, `ask` or `must-ask`.
If omitted: `must-ask` in a written table.

### `implementation`

Classify implementation choices.

Form: `decide`, `ask` or `must-ask`.
If omitted: `must-ask` in a written table.

### `tests`

Classify changes to tests.

Form: `decide`, `ask` or `must-ask`.
If omitted: `must-ask` in a written table.

### `dependency`

Classify dependency choices.

Form: `decide`, `ask` or `must-ask`.
If omitted: `must-ask` in a written table.

### `departure`

Classify departures from the agreed plan.

Form: `decide`, `ask` or `must-ask`.
If omitted: `must-ask` in a written table.

### `findings`

Classify findings to act on.

Form: `decide`, `ask` or `must-ask`.
If omitted: `must-ask` in a written table.

### `narrow`

Classify a worded case within a kind.

Form: Up to 13 narrow items.
If omitted: No narrow items.

## A `reaches.narrow` entry

### `kind`

Choose which kind the item narrows.

Form: One of the seven kind keys in `reaches`.
If omitted: Required.

### `words`

Describe the narrower case.

Form: 1 to 120 bytes of text with no control character.
If omitted: Required.

### `class`

Choose what reaches the requester for this case.

Form: `decide`, `ask` or `must-ask`.
If omitted: Required.

## The project's `ways.toml`

### `format`

Select the file format.

Form: Integer; this build reads `1`.
If omitted: `1`.

### `offer`

Offer these ways to the project. Those with `takes` are the chat's exits, in this order.

Form: At least one distinct way name.
If omitted: Required.

### `default`

Choose which way a start uses when it names none.

Form: An offered way name that is not a landing exit.
If omitted: The first offered way that is not a landing exit.

### `defaults`

Set defaults shared across the project's ways.

Form: A project defaults table.
If omitted: Use the stock defaults and project settings.

### `tasks`

Define gates for `defaults` to name.

Form: Up to 8 named default gate recipes.
If omitted: No project default gate recipes.

### `chat`

Set how the project's chat runs. The chat is not a way.

Form: A chat recipe table.
If omitted: The stock's chat recipe.

## The project's `[defaults]`

### `landing`

Set member-by-member landing defaults for each target.

Form: A table of landing tables, keyed by `base` and `held`.
If omitted: Use the stock's landing requirements.

### `gates`

Choose default reviews for each target.

Form: A table of gate-name lists, keyed by `base` and `held`.
If omitted: Use the stock's gates.

### `reaches`

Choose what reaches the requester.

Form: A reaches table, taken whole.
If omitted: The project's classes settings, or the stock classes table.

### `sets`

Name groups of paths for the project's default rules.

Form: Up to 6 named path sets.
If omitted: No default path sets.

### `rules`

Add landing requirements by path. No way or start can lift a covering rule.

Form: Up to 8 path rules.
If omitted: No default path rules.

### `combine`

Set how trains combine their members; a member's `share.combine` can override it.

Form: A table of `main` and `other` methods.
If omitted: Use the project's landing settings.

## The methods in `[defaults.combine]`

### `main`

Combine train members into the repository's landing branch.

Form: `merge` or `squash`.
If omitted: `merge`.

### `other`

Combine train members into any other branch.

Form: `merge` or `squash`.
If omitted: `squash`.

## The targets in `[defaults.landing]`

### `base`

Set defaults for landing into the repository's landing branch.

Form: A landing table.
If omitted: The stock requires CI and an up-to-date head, with no approvals.

### `held`

Set defaults for landing into a branch held by the starting task.

Form: A landing table.
If omitted: The stock requires neither CI nor an up-to-date head, with no approvals.

## The targets in `[defaults.gates]`

### `base`

Set default reviews for landing into the repository's landing branch.

Form: Up to 8 distinct gate recipe names from `ways.toml`'s `tasks`.
If omitted: The stock `review` gate for ways that use this default; stock rule 1 adds no review.

### `held`

Set default reviews for landing into a branch held by the starting task.

Form: Up to 8 distinct gate recipe names from `ways.toml`'s `tasks`.
If omitted: No stock gates.

## A `defaults.sets` entry

### `name`

Name a path set for rules to refer to.

Form: A name unique among the default path sets.
If omitted: Required.

### `patterns`

Include paths matching any pattern in the set.

Form: 1 to 6 path patterns, each 1 to 80 bytes.
If omitted: Required.

### `reaches`

Set the minimum class for a choice touching this path set.

Form: `decide`, `ask` or `must-ask`.
If omitted: No class; the set can still serve landing rules.

## A `defaults.rules` entry

A default path rule needs at least one of `ci`, `up_to_date`, `approvals` and `gates`.

### `sets`

Add requirements to changes touching one of these sets, unless `unless_only` reverses the test.

Form: 1 to 6 distinct names from `defaults.sets`.
If omitted: Required.

### `unless_only`

Match all changes except those touching only the named sets.

Form: Boolean.
If omitted: `false`.

### `ci`

Require passing CI to land.

Form: Boolean.
If omitted: This rule adds no CI requirement.

### `up_to_date`

Require the head to include the landing branch before landing.

Form: Boolean.
If omitted: This rule adds no up-to-date requirement.

### `approvals`

Require approvals by people on the forge. An agent's verdict does not count.

Form: Up to 4 approval tables, no role twice.
If omitted: This rule adds no approvals.

### `gates`

Add these gates wherever the rule matches.

Form: Up to 8 distinct gate recipe names from `ways.toml`'s `tasks`.
If omitted: This rule adds no gates.

## A gate recipe in `ways.toml`'s `[tasks.NAME]`

### `executor`

Choose the agent for a default review.

Form: An agent table with a named charter and no `later`.
If omitted: Required.

### `contract`

Take the review as a verdict.

Form: `verdict`.
If omitted: Required.

### `doing`

Show this word while the task runs.

Form: 1 to 14 bytes of UTF-8 with no ASCII uppercase letter or control character.
If omitted: The generic running state.

### `lens`

Say what the review judges by.

Form: 1 to 120 bytes of text with no control character.
If omitted: No lens.

### `advisory`

Let the gate advise without blocking landing.

Form: Boolean.
If omitted: `false`.

### `freshness`

Count a verdict at the head it judged, or also across clean updates from the landing branch.

Form: `exact` or `clean`.
If omitted: `clean`.

## The chat's recipe in `[chat]`

### `executor`

Choose the chat's charter and optional settings and models.

Form: An agent executor table.
If omitted: Required.

### `contract`

Give the chat a report contract.

Form: `report`.
If omitted: `report`.

### `holds`

Give the chat its own copy.

Form: `["copy"]`.
If omitted: Required.

### `conversation`

Run the chat in a conversation.

Form: `true`.
If omitted: Required.

### `wakes`

Choose when to wake the agent.

Form: Distinct names from `results`, `questions`, `news`, `words` and `timers`.
If omitted: The charter's wake policy.

### `budget`

Ask for funds at the task's start, within policy and parent limits. A start flag or tool split can set the work's value.

Form: A nonnegative amount in the deployment's unit, up to 184,467,440,737,095,516.15 with at most two decimals.
If omitted: The creation's budget.

### `deadline`

Set a deadline within the applicable ceilings. A start can set its own deadline.

Form: 60 to 31,536,000 whole seconds from the task's start.
If omitted: The project's template for this kind of work.

## A standing role's grant lines

Write grant lines once each, from the first byte of a line. A value may appear only once across both `May` lines.

### `Ways:`

Let this standing role start the named ways.

Form: 1 to 16 distinct comma-separated way names.
If omitted: No grant; a `May` line without `Ways:` is a fault.

### `May set:`

Let the standing role set these values within the floor.

Form: 1 to 8 distinct comma-separated grant values.
If omitted: No values may be set.

### `May tighten:`

Let the standing role add these requirements but not remove them.

Form: Distinct comma-separated names from `ci`, `up_to_date` and `approvals`.
If omitted: No values may only be tightened.

## A standing role's grant values

### `ci`

Grant control of the requirement for passing CI.

Form: `May set:` or `May tighten:`.
If omitted: Not granted.

### `up_to_date`

Grant control of the requirement for an up-to-date head.

Form: `May set:` or `May tighten:`.
If omitted: Not granted.

### `approvals`

Grant control of the required approvals.

Form: `May set:` or `May tighten:`.
If omitted: Not granted.

### `llm`

Grant the choice of model, effort and speed.

Form: `May set:` only.
If omitted: Not granted.

### `producer`

Grant the choice of change producer.

Form: `May set:` only.
If omitted: Not granted.

### `priority`

Grant the choice of a task's priority.

Form: `May set:` only.
If omitted: Not granted.

### `deadline`

Grant the choice of a task's deadline.

Form: `May set:` only.
If omitted: Not granted.
