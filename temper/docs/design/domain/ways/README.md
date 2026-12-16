# A piece of work's way

Provisional, 2026-11-28, revised 2026-11-29, from `../../draft/ways.md`,
sections 4, 5, 7 and 11, and `../../draft/ways-recipes.md`, sections 1
to 4 (`../../draft/ways.execution.md`, W4, W5, W6, W7, W8 and W12), and
revised 2026-12-03 from `../../draft/ways-only.md`, 3.2, 3.3, 4 and 6.2
(its part O1), for one start and one default, from its 5.2 and 5.3
(its part O2), for a role's `start`, and from its 3.3, 7 and 9 (its
part O6), for no work of no way. How a piece
of work picks a way when it starts, how temper resolves that way to the
work's recipes at the project's repository revision, what the work
records and starts from that record, the rule its changes add to the
floor, what reaches its requester, and what a standing role's grant
lets it start and set. What alone makes a root of work is `roots.md`;
what a running task says, `doing.md`. The four layers of values are
`values.md`; a standing role's use of ways is `roles.md`.
A way's file is
`../../protocol/way-file.md`; the recipes' admission is jig's
(`jig/docs/design/domain/tasks/recipes.md`); the terminal's commands
are `../../client/ctl/ways.md`.

## 1. In one page

- **A start names a way, or takes the project's default** (2), the
  stock's where the project has no `ways.toml`; the way's `start` recipe
  says what is made, and no start names a kind of work. `chat start`
  names none: it starts the chat, from `[chat]`, by its own request
  (`../copies/README.md`, 6). No other path makes a root of work, and
  work of no way that has ended reads with no way (`roots.md`).
- **Values in four layers** (`values.md`, 1): the floor always holds; below it the
  work's own value wins over its way's, and its way's over the
  project's default. A way's models are taken at each task's creation
  as far as the deployment can run them, so a way runs on any
  deployment.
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
- **A standing role** (`roles.md`, 1) starts the ways its grant names and sets the
  values it gives, its grant lines of its own words; a way starting with
  a gathering it proposes to its person.

## 2. A start

- **One start** (`../../draft/ways-only.md`, 4.1): `StartWork {
  project, way, words, repository, into, from, values, after }`, which
  `temper ctl work start` sends (`../../client/ctl/ways.md`, 1), an
  accept of a chat's offer makes (`../copies/offers.md`, 3), and a
  standing role's call makes as its own (`roles.md`, 1). It names no
  kind of work: the way's `start` recipe says what is made, an agent, a
  change, a gathering or a person, resolved as 4 says. Only a landing
  exit needs code: `from`, the files a Save writes, or a chat's offer
  (`../../protocol/way-file.md`, 4.4). A delegate exit taking `diff`
  starts its work without a landing first when no code is handed in.
  A run gives words alone.
  A way whose start is an agent in a conversation starts as its recipe
  resolves, or where that can't be made outside a chat is refused,
  ``way `talk` starts with an agent in a conversation; only a chat holds
  one``.
- **The ways offered:** where the project's `.temper/` in force holds
  `ways.toml` (`../forge/temper-dir-stock.md`, 2), its `offer`, no stock
  way; else the stock ways, `land`, `change`, `goal` and `milestone`
  (`../../protocol/way-file.md`, 8). Fabrig has no `ways.toml` and uses
  these stock ways. A project with no home has nothing to read and is
  also offered the stock ways.
- **The default** (`../../draft/ways-only.md`, 4.2), for a start naming
  no way and handing in no code: `ways.toml`'s `default`, else the first
  way `offer` names that isn't a landing exit
  (`../../protocol/way-file.md`, 4.4); the stock's is `change`, its first
  such way. None is refused, naming the
  ways offered, ``no default way in acme; it offers land``. A standing
  role's default is its grant's (`roles.md`, 1). With `from` and no way, take the
  first offered landing exit (`../forge/change/opened.md`, 2).
- **`into`** (`../../draft/ways-only.md`, 4.3) names the root task of a
  piece of work whose start recipe gathers: the task is made beneath it
  from its `gathers` recipe, with the start's words and values as a
  gathered goal takes them (`../milestones.md`, 4). `way` beside it is
  refused, since the work's way decides.
- **Code acting on a setting** starts a way too, resolved as here, the
  stock's where the project has no `ways.toml`: a repair, as the
  triager's delegate (`../red-repairs.md`, 4.3), and each of a follow's
  changes, beneath its follow task (`../forge/follows.md`, 4).
- **The chat:** `temper ctl chat start` naming no template starts the
  chat by its own request, `StartChat { project, words, budget,
  deadline, llm }` (`../copies/README.md`, 6;
  `../../client/ctl/ways.md`, 4), since a chat is no work: its recipe
  `[chat]` from the project's `ways.toml`, the stock's where it has none
  or names none, resolved as 4 says. Refused, after the party's own: a
  project whose home its work may not write; unread, which waits; a
  project's set holding no file for the chat's charter, naming it,
  ``acme's ways hold no chat charter: .temper/charters/chat.md; temper
  ctl charter copy chat writes the stock's``; then jig's refusals of the
  creation.
- **No other path makes a root of work** (`roots.md`): a party's own
  batch, and a run's outside a way's work, are refused one that is
  work, naming the ways.
- **While its home's `.temper/` is unread**, none read or none judged
  since its home changed, a start waits, saying why
  (`../forge/temper-dir-stock.md`, 2): the engine answers it as
  unread, and the terminal waits and asks again
  (`../../client/ctl/tools-waiting.md`, 1).
- **The web and the TUI** start a chat in its own copy with `StartChat`,
  and work through its offers; Ask temper from its template.
- **Refusals, in order,** in words that name ways, recipes and
  executors, never a kind of work (`../../draft/ways-only.md`, 6.2): the
  party's own (a role, the project), as any start's; `way` beside
  `into`, ``--into: task 812's way decides what it adds; name no way
  beside it``; unread, which waits; with `into`, a task of no way,
  ``--into: task 812 has no way``, or one whose start gathers nothing,
  ``--into: way `fix` starts with a change; --into needs a gathering``;
  without it, a way not offered, ``way `fast` isn't offered in acme; it
  offers change, goal, milestone``, no default (above), or a landing
  exit with no `from`, ``way `land` lands code you hand in: give --from BRANCH``;
  code on a
  way taking neither `branch` nor `diff`, ``way `change` takes no code:
  leave out --from``; the source refusals of `../forge/change/opened.md`, 2; a way that doesn't resolve (4); an input its start can't
  take: `repository` where the start recipe holds no branch and is no
  change, ``--repository: way `milestone` starts with a gathering, which
  holds no branch and makes no change``, then a `priority` where it
  isn't tracked (`values.md`, 1), ``--priority: `talk`, the start of way
  `quick-chat`, isn't tracked; only tracked work has a priority``,
  where a change's start takes it as its own (`values.md`, 1); a deadline
  past its bound (`values.md`, 1); then jig's refusals of the creation,
  as any creation's (authority, funds, bounds).
- **The answer** names the work's root task, its way and its source,
  and each value the start set that was ignored (`values.md`, 1).

## 3. Values in four layers

Moved to [`values.md`](values.md), section 1.

## 4. Resolution

- **Its inputs:** the way's file and `ways.toml` from the project's
  repository revision's `files`, read by `../../protocol/way-reader.md`, 1,
  or the stock way's file and the stock's defaults; the project's kinds
  6 and 8; the project's merged templates 1, 2 and 8, the shapes its
  recipes take (`values.md`, 1); the work's own values (`values.md`, 1);
  the charters of the project's set at that revision (5); the work's person requester, the person who
  starts it or a standing role's person; and the deployment's forge
  connector. A proposal view draws the path with the proposal's settings
  laid over the project's; a read past `root.loads.loads` proposal views
  in flight is answered busy.
- **Its output,** the work's recipes as jig keeps them
  (`jig/docs/design/domain/tasks/recipes.md`, 2):
  - the way's name; its shown name, the way's `headline`
    (`../../protocol/way-file.md`, 2); its source, ``acme/shop at 1a2b3c4d5e6f`` as a set's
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
  tracking are the recipe's through the layers. Its LLM choice is none:
  jig holds every creation from a template to the template's choice
  exactly (`jig/docs/design/domain/tasks/recipes.md`, 4), so a choice
  there could be neither replaced by the work's nor dropped where the
  deployment can't run it. The recipe keeps its models as a text of
  temper's instead (6), by name, since a model the catalogue lacks has
  no index.
- **The chat** (`../copies/README.md`): `[chat]`'s agent, a template in
  a conversation, listed and untracked, with no closer, whose
  resources name the copy's symbol (`../copies/README.md`, 2), so that
  its task holds a copy as a goal's holds its branch; and whose
  authority allows no task beneath it, so that jig refuses every
  creation it asks for, a leaf's included (`../copies/README.md`, 4).
  Its run is Finite in conversation, and its `finish` parks it (jig's
  `domain/hosts/charters.md`, 4). Its charter is 5's, the stock's
  `chat`, or a project's file of `[chat]`'s agent's name. Its model is
  its start's (`../copies/README.md`, 6).
- **A gathering holding a branch** (`../milestones.md`, 12): template
  8's shape with the gathering's executor named, ended by the goal
  closer as a goal's template is, and its resources naming *its own
  goal branch*, so that its milestone holds a branch from its making
  (jig's `domain/tasks/gatherings.md`, 2). Its branch's change text is
  an agent's branch's (6), its `catch_up` with it.
- **Approvals that can be met:** each approval the layers leave a
  change's or a branch's landing is checked as a kind 1 rule's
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
  recipe's charter from the work's set, but one whose charter is the
  deployment's reviewer word for word, which is the floor's review (7).

## 6. The record, and what the work starts

- **One record, made with the work:** the start's creation carries the
  work's recipes, and jig keeps them on the work's root from the
  decision that makes it (`jig/docs/design/domain/tasks/recipes.md`,
  3). Only temper's engine gives recipes: no client's or agent's
  creation carries them.
- **Named by the way's own words** (`../../draft/ways-only.md`, 6.3):
  the recipes' name, shown name, source and revision are the way's (4),
  at a start, an accept and a move alike; a chat's name is `chat`, its
  source the chat's, with no shown name. jig names them on the root's
  read and line, and each task's recipe on its own, past the work's end
  (`jig/docs/design/domain/tasks/recipes.md`, 8), so a client draws a
  piece of work from its way's words, never from a label. Work of no
  way names none.
- **temper's parameters,** stored with the recipes and read by temper
  alone, numbers and texts as a procedure's are, each text written in
  the way file's own form so every later build reads it
  (`../../protocol/way-reader.md`, 1.1):
  - *the work's:* its classes (8), a `[reaches]` table written whole;
  - *an agent's recipe that names models:* its models, as its executor
    writes them, read at each creation from the recipe (`values.md`, 1);
  - *an agent's or a person's recipe naming `doing`:* its word
    (`doing.md`, 4);
  - *a change's recipe, and an agent's that holds a branch:* a change
    text, what the change procedure takes for what it lands
    (`../forge/change/README.md`, 1): its `into`, its producer's charter
    and models, its questions route, and the work's own rule (7) with
    each gate's charter and models; a change's own priority
    (`values.md`, 1); and its share (`../landing-share.md`, 2). The root
    copies it onto each change it makes from the recipe, as one parameter
    of the change's, in place of the producer's and the route's of today;
  - *the stock Pair's holder, in a record of the build before:* the
    name of the recipe its `offers` named, retained as historical text,
    never used to select an exit (`../copies/offers.md`, 8).
- **A change records its way** as it starts, from that parameter: its
  rule (7), its own priority and its share, and the name of its work's
  way from jig's record of the work, so that forming judges another
  change's share against it from the change's row alone
  (`../landing-share.md`, 6).
- **A change's agents take their recipes' models:** when a change of
  the work starts, its producer recipe's models, taken as `values.md`, 1,
  says for the producer's charter and the change's authority and
  completed whole from that charter, become its producer choice where
  its LLM parameter names none
  (`../forge/change/README.md`, 1), so its producer, repairs, resolutions
  and checks run by them. Each of the way's own agent gates keeps its
  recipe's models, taken and completed the same way for its charter, and runs by them
  where the parameter names no review choice. A way's gate that is the floor's review (7) runs as that
  review does. A model the deployment drops while the change runs fares
  as a producer choice the `change` tool gave would.
- **What the work starts is made from the record,** never from the way
  looked up again: the start's task from the `start` recipe; a goal a
  person adds to the work's gathering, from its `gathers` recipe; a task
  an agent starts with `start`, from the recipe its `delegates` names, a
  change's with the call's repository, words and dependencies added
  (`../agent/tools-start.md`, 4); and the change an accepted offer opens, from the change text the
  offer keeps, rooted at the person and made along no edge
  (`../copies/offers.md`, 3.1). A delegate exit's accepted offer starts
  its way's work as a start does, from the way's recipes resolved at the
  accept, but beneath the chat: a work of its own, along no edge of the
  chat's, requested by the chat and funded by the person
  (`../copies/offers.md`, 3.2; jig's `domain/tasks/recipes.md`, 3).
  The creation's own values (`values.md`, 1) go over the template's, and jig admits
  it only along an edge, within `at_most`, counting the creator's
  children of that recipe, live and ended
  (`jig/docs/design/domain/tasks/recipes.md`, 4).
- **`start` names a recipe:** `recipe`, a name; left out, the one
  recipe the caller's recipe `delegates`, whatever its executor. None,
  or several, is refused, naming the recipes it may start, which the
  run's brief lists (`../agent/tools-start.md`, 4 and 5.2). A run of the
  build before calls `change` or `goal` with `recipe`, each taking its
  own executor's recipe.
- **A change's `into`:** `"parent"` is the branch the change's starter
  holds; `"base"`, the landing branch of the call's repository. `start`
  names no landing and no branch, and a `change` call naming another
  landing branch, or `branch: "mine"`, is refused in a way: the recipe
  says where it lands. A catch-up's `merge` stays the
  starter's (`../forge/updates.md`, 1).
- **Not a way's:** a task that can start nothing and holds nothing, an
  advisor (`../agent/tools-start.md`, 4), is made in the work along no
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
  gate of its recipe's name, judged by that recipe's charter at its
  models (6), its verdict counted for the work's rule alone; the floor's gates keep their
  numbers and count for the floor alone.
- **Each as its recipe writes it** (`../../protocol/way-file.md`, 3): a
  way's gate blocks, unless `advisory`, whose verdict is read and
  reported and holds nothing, as a floor's advisory gate's; its verdict
  counts at the heads its `freshness` names, `exact` its head alone and
  `clean` the heads its clean updates lead through
  (`../forge/change/gates.md`, 1); and its `lens` is a line of its
  review's words, and of the opening of a repair it asks for, so its
  judge judges by it whatever its charter says
  (`../forge/change/gates.md`, 1; `../forge/change/repairs.md`, 1). Only
  a blocking way's gate adds a criterion to the work's rule.
- **One review for both:** a way's gate without a lens or model choice
  may share a floor gate's deployment reviewer. A capped gate shares
  none (`../forge/change/review-rounds.md`, 2). **Its judge is the
  floor's** where
  the gate names the deployment's reviewer, or names a project charter
  whose `settings` name the deployment's reviewer and whose instructions
  and parts, in the work's set (5), are byte for byte the deployment
  reviewer's at the deployment's revision when the change records its
  rule (2026-11-29): copying the stock's `reviewer` into
  `.temper/charters/` so a way may name it buys no second review. The
  review still runs kind 3's reviewer, the deployment's charter
  (`../../draft/ways.md`, 5.4). Words that differ in any byte, a
  project's own edit or a later release's change to the stock's, are a
  reviewer of its own, and both run. **The reviews' words say which
  applied:** the floor's review names the way's gate it judges too, and
  a way's gate reviewing apart says why: its lens, its own model, or its
  charter not the deployment's reviewer word for word. It blocks where either counts it
  blocking, and is asked again at a clean update's head where a
  blocking count of it is `exact`; each count judges the one verdict by
  its own freshness. A gate with a lens or its own model choice is a
  review of its own, since it differs from the floor review.
- **The defaults' rules** add to a change touching one of their sets,
  its paths matched against the sets' patterns
  (`../forge/attention.md`, 6);
  one with `unless_only`, to every change but one whose every path
  matches its sets' patterns. A comparison not known covers every rule,
  `unless_only` or not (`../forge/change/gates.md`, 2); a change touching
  no path is covered by none. No way or piece of work lifts one.
- **Several approvals** each hold the change: a landing's or a rule's
  `approvals` are one criterion apiece, beside the floor's of the same
  role, never merged with them.
- **A branch's landing,** a goal's held branch landing whole by its
  closer, takes its recipe's parameters: its `into`, its rule and its
  gates (`../forge/branches-closer.md`, 1).
- **Work of no way** has no rule of its own: its criteria are today's.

## 8. What reaches the requester

- **A decision in a piece of work** is judged by the work's classes, in
  place of the project's items (`../forge/attention.md`, 5 and
  6): the project's path sets, the fixed waits and Always ask still apply,
  the strictest winning.
- **A change's builder** is judged for the change's person requester
  where the change is work of a way of the project's own `ways.toml`
  (`../forge/attention.md`, 5): a stock way's change, and a project
  without the file, ask as before (the requester, 2026-11-29).
- **The classes alone:** who holds a work's escalations, its progress
  cadence and its push stay later (`../../draft/ways.md`, 14).
- **`decided`'s `under`** names an item with words of the call's kind
  by its number in the work's classes: a set has no item with words.
- **Work of no way** is judged by the project's classes alone.

## 9. Running work keeps its way

- **A change to a way reaches new work only:** a landing on the home
  repository moves the project's repository revision, and running work
  keeps its record. The floor's change reaches running work at its next
  step, a landing that moves the project's rules or sign-off as a stored
  rule's change does (`../forge/guards.md`, 3 and 4).
- **Moving to the newest:** the work's requester may move it
  (`../../client/ctl/ways.md`): temper resolves the work's way at the
  project's newest revision, with the work's own values as it started,
  and jig replaces the work's recipes and set, refusing where the newest
  lacks a recipe a live task of the work was made from
  (`jig/docs/design/domain/tasks/recipes.md`, 5). It is refused, too,
  where the way is no longer offered or doesn't resolve (4). Tasks made afterwards take the newest; those
  already made keep theirs.
- **Work of no way** that ended reads from what it stored, with no way,
  never matched to one after the fact; none runs (2).

## 10. Standing roles

Moved to [`roles.md`](roles.md), section 1.

## 11. Upgrades

- **No version moves.** jig's tasks family gains the work's recipes and
  each task's recipe, with their defaults
  (`jig/docs/design/domain/tasks/recipes.md`, 7); the change rows gain
  their rule and their gates' identities, defaulting to none, and then
  each way's gate its blocking, freshness and lens and each path rule
  its `unless_only`, defaulting to what a row before them meant:
  blocking, exact, no lens, and not `unless_only`
  (`temper/crates/temper-protocol-store-codec/schema/store-v25.schema`); the
  clients' wire gains the start, the ways read and the move
  (`../../client/ctl/ways.md`), each a field or a request with its
  default (`../../protocol/wires.md`, 9).
- **A store an earlier build wrote** may hold work with no recipes: it
  reads as having no way, and none of it is live once the build that
  ships 2's *No work of no way* runs (`../../draft/ways-only.md`, 9).
- **Models (W6):** a recipe's models are a text parameter of temper's on
  the recipe, which a record written before W6 lacks: its tasks choose
  none and run as before. The change rows' way gates gain their kept
  models, defaulting to none; a change's producer choice is the field it
  had. The clients' wire gains `way list`'s ignored lines, each a field
  with its default (`../../client/ctl/ways.md`, 4). No worker sees
  anything new: a task's choice reaches its runs as any task's does.
- **Models by member:** a recipe's models text written before
  `sub_agents = []` was told from absent reads as
  `../../protocol/way-file.md`, 11 says; a task a recipe made before
  holds its choice whole and runs as before, since a stored choice that
  names every member means what it did (`../../draft/archive/charter-models.md`,
  4).
- **Each build talks to the one before:** a client of the build before
  sends no start of a way and reads no ways; a worker sees assembled
  text, as from any charter.
- **A role's grant** is words: a role an earlier build started holds
  none and runs as one with no grant (`roles.md`, 1); a build before this
  one reads the lines as words alone. The `change` and `goal` tools' new members
  move the host tools' version, and the engine answers the version
  before by its adapters, a call of it naming none
  (`../../protocol/wires.md`, 7). A role's create carries the lines in
  its words, and a proposal's batch keeps
  its recipes in the store as jig's tasks family already holds them: no
  store layout and no client wire moves.
- **Priority and deadline** add no stored member and no wire field: the
  work's recipes keep the values resolved at its start, so work an
  earlier build started keeps its own, and a start's refusal of an
  untracked `--priority` or of a deadline past its bound is
  `WorkRefused`'s words, a tool's the words of its refusal.
- **One start** (`../../draft/ways-only.md`, 9): the clients' wire's
  `StartWork` loses `command` and renames `milestone` `into`, `StartChat`
  joins it, `OfferedWay` trades `command` for `start` and `inputs`, and
  a ways batch's `default` is one name (`../../client/ctl/ways.md`, 4):
  a layout change, so a client of the build before is refused at its
  hello (`../../protocol/wires.md`, 9). No stored value moves: a work's
  record holds its recipes and never held a command. `ways.toml`'s
  `[default]` table is no longer read
  (`../../protocol/temper-dir.md`, 10).
- **One start for agents** (`../../draft/ways-only.md`, 5.2 and 5.3):
  the host tools' contract moves to version 22, adding `start`
  (`../agent/tools-start.md`, 7); a run in flight keeps `goal` and
  `change`. No stored value moves; a role with no grant in a project
  with no `ways.toml` starts the stock's default from then on.
- **The way on the wire** (`../../draft/ways-only.md`, 6.3): jig's
  recipes gain their shown name, an ended root's record and a summary
  the work's names, and jig's task line its work, recipe and a root's
  names, each a member with its default
  (`jig/docs/design/domain/tasks/recipes.md`, 7): jig's clients' layout
  moves, so a client of the build before is refused at its hello. Work
  an earlier build started names its way with no shown name, and keeps
  its names past its end once its root ends under this build; a work
  whose root ended before it names none once the work has ended, as
  work of no way.
- **No work of no way** (`../../draft/ways-only.md`, 9): the user sees
  that none is live on dev.fabrig.ai when the build that ships it is
  deployed; the build keeps no path for one, and no stored value moves.
  A chat of the build before that calls `goal` or `change` is refused
  (2).

## 12. Testing

Focused, with fuzzy where it says; a world story crossing the root in
temper's world.

- **Starts:** a start in each stock way and in a project's own, naming
  its way and taking the default, written and not; `into` a gathering's
  work; each refusal of 2 by its words, an approval no one can sign
  among them; a chat started by `StartChat`; the answer naming what was
  ignored.
- **Resolution:** every value (`values.md`, 1) at each layer, the most
  specific winning, left out falling through; the stock ways resolving to the
  templates and edges of their files. Fuzzy: any way the judgement takes
  resolves, and the same twice.
- **The record:** made with the root in one decision; a goal added to a
  milestone, a goal tool's task and a change tool's change made from
  their recipes; a creation along no edge, past `at_most` or naming a
  recipe no edge reaches, refused naming the way and the recipes; the
  root's read naming the way's headline as the recipes' shown name, a
  stock way's and a project's own, a move's newer headline after it,
  and a chat's none.
- **The rule:** a way's approval holding a change the floor would land;
  a way's gate judged by its charter beside the floor's review; the
  stock's `change` in a stock project reviewed once, `land` not at all
  but where its file's rule asks a review; a default rule by path; a goal's
  branch landing by its recipe.
- **The rule, as written:** an advisory way's gate holding nothing; a
  `clean` one counted at a clean update's head and an `exact` one asked
  again there; a lens in its review's words and its repair's opening,
  and a gate with a lens reviewed apart from the floor's review; two
  approvals of two roles each holding the change; an `unless_only` rule
  adding to a change touching a path outside its sets and not to one
  touching only them, and covering when the comparison isn't known. A
  story from a way's file to a judged change, over the fake forge.
- **Reaches:** a decision in a way's work judged by its classes, the
  path sets still winning.
- **Models:** a start, a goal tool's task and a gathered goal taking
  the members their recipe names and leaving the rest: a recipe of
  `sub_agents` alone naming no main, `sub_agents = []` naming none and
  absent leaving them, an `effort` with no `model` naming the charter's
  first; each part dropped alone where the catalogue, the settings
  charter or the authority refuses it and left, a list wholly dropped
  left, `later` on a charter that resumes, and no choice where nothing
  is kept; the start's flags over the recipe's, member by member, a
  start's account with no model leaving the main, and its ignored flags
  still said; a change's producer, a repair and a way's gate taking
  their recipes' models completed whole, the `change` tool's roles
  replacing them; a record without models running as before. Fuzzy: any choice within the bounds, against
  any catalogue and charter, makes a creation jig admits.
- **Priority and deadline:** a recipe leaving them out taking its
  shape's template as the project's policy overrides it, of each shape;
  a written value winning, and the start's flags on its start recipe
  alone; a gathering tracked at template 8's priority; a start's
  `--priority` refused where its start recipe is an agent or a person
  that isn't tracked, and taken as a change's own where it is a change;
  a change's own priority ordering it in its queue, kept while its
  goal's moves, and a change of a way without one following its goal; a
  deadline past its bound refused in the words of `values.md`, 1, at a
  start, by a start's `--deadline`, for a milestone's goal and from a `goal` and a
  `change` tool, with no task made, and one at its bound admitted.
- **Moving and keeping:** a landed change to a way reaching new work
  alone; a move to the newest, and one refused for a missing recipe.
- **A story:** `change` and `milestone` started from `temper ctl` in a
  project whose `.temper/` holds them, end to end over the fake forge;
  and fabrig's home with its landing and CI files judged with no fault,
  using the stock reaches with no path sets, the stock default and
  named ways, and the stock chat exits.
- **Roles,** in temper's engine world: granted ways started by `start`
  by name, and the grant's first way as its default; each
  refusal of `roles.md`, 1, in its order; a value set freely, one
  tightened and one loosening refused; no grant starting the project's default and setting
  nothing; a stock way named in a project without `ways.toml`, and a
  call naming none there starting the stock's default; another run's
  `way` refused (`../agent/tools-start.md`, 8). A
  role's call naming a way that starts with a gathering proposed to its
  person, accepted as theirs with its recipes
  and a goal added along `gathers`, and rejected. Its `delegate` of an
  agent refused in every project, a person task and a follow made;
  its amendment of a work's LLM choice refused without `llm` and taken
  with it.

## 13. Later

- **The pages** (W14), a way's gate shown
  by its name and lens among them: the clients' wire carries a gate's
  number, kind, blocking and verdict alone.
- **An advisory review that fails twice** holds the change, as any
  review's second failure does (`../forge/change/gates.md`, 1): a
  failure is no verdict, so `advisory` doesn't reach it.
- **A work's values amended** after its start, beyond the move to the
  newest revision.
- **A role's further acts** (`roles.md`, 1): adding a goal to its person's
  milestone; moving its work to the newest revision; a grant given or
  changed by a command of its own, beyond an amendment of the role's
  words; a proposal refused at its acceptance where the project's
  charters moved since it was made; pairing on a person's behalf
  (`../../draft/ways.md`, 7.1).
- **The stock floor's landing branch** (`../../draft/ways.md`, 5.5): a
  pattern naming a repository's landing branch whatever its name. It
  waits, since it changes how a project without `ways.toml` lands.
