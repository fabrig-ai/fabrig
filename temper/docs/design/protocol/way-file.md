# A way's file, and `ways.toml`'s defaults

Provisional, 2026-11-28, revised 2026-11-29, from
`../draft/ways-recipes.md`, sections 1 to 4, `../draft/ways.md`, 5.2,
5.3 and 7.3, and `../draft/ways-temper-dir.md`, sections 1 to 3
(`../draft/ways.execution.md`, W4, W5, W6, W7, W8, W12 and W13), and
`../draft/one-door.md`, sections 4.2 and 7 (`../draft/one-door.execution.md`,
C1), and revised 2026-11-30 from `../draft/archive/temper-dir-settings.md`, 4.3
(`../draft/archive/temper-dir-settings.execution.md`, S2), for `[defaults]
combine`, 2026-12-01 for `line`'s bound, 2026-12-02 for `takes`
on a person's start, and 2026-12-04 for `../draft/land-first.md`, 3. What a way's file
`.temper/ways/NAME.toml` says, what it takes from a chat's offer, what
`ways.toml` adds for the project's defaults across its ways and for the
chat's own recipe, the stock ways' own files, the checks they
add to the judgement of `.temper/` (`temper-dir.md`, 8), and the lines
of a standing role's grant. How a way
is resolved and run is `../domain/ways/README.md`; the chat, its copy
and its exits are `../domain/copies/README.md`.

## 1. In one page

- **A way's file** (2) is a heading, a `start` and at most 8 task
  recipes, `[tasks.NAME]`, with an optional `[reaches]` table (5), and
  `takes`, what its start reads from whoever hands work in (4.4): a way that
  takes something is one of the chat's exits.
- **A recipe** (3) says its executor and, by what that executor is, its
  contract, holdings, edges, wakes and figures, and for a change or a
  branch, how it lands (4). An agent's executor may choose its models by
  the catalogue's names (3.1), judged by their form alone.
- **`ways.toml`'s defaults** (6): `[defaults]`, what every way takes
  where it says none, and `[tasks]`, the gate recipes the defaults name;
  and **`[chat]`** (6.1), the chat's recipe, an agent in a conversation
  holding a copy, the stock's where it is left out.
- **Read by one reader** (7): the judgement, the forge's revision and
  the engine's resolution read the same text to the same values; a key a
  later design adds is refused by name until the build that reads it.
- **The stock ways** (8) are files in temper's build, `land`, `change`,
  `goal` and `milestone`, with the stock `[chat]`, read by the same
  reader.
- **The judgement's checks** (9), in a fixed order, each `FILE:LINE:
  why`.

## 2. A way's file

TOML read by `skein-toml` (`skein/docs/design/data/toml.md`), within
`temper-dir.md`, 3.2's bytes, its keys at format 1:

| Key | Its value | Absent |
|---|---|---|
| `format` | `temper-dir.md`, 7 | 1 |
| `headline` | UTF-8, 1 to 120 bytes, no control character | a fault |
| `line` | UTF-8, 1 to 160 bytes, no control character, held where a change writes it (below) | none |
| `start` | the name of one of its `tasks` | a fault |
| `tasks` | a table of 1 to 8 recipes, each key a name (`temper-dir.md`, 4) | a fault |
| `reaches` | a classes table (5) | the defaults' (6) |
| `takes` | what its start reads at any door (4.4): an array of `diff`, `branch`, `words` and `documents`, none twice | none: no chat offers it |

- **The way's name** is its file's stem; its tasks' names are its own
  (`../draft/ways.md`, section 9), and name nothing outside it. `chat`
  names no way, since it is the chat's record's (6.1;
  `../domain/copies/README.md`, 6): ``.temper/ways/chat.toml: `chat`
  names the chat's recipe, `[chat]` in ways.toml; give this way another
  name``.
- **An unknown key is a fault,** at any depth, as in `ways.toml`
  (`temper-dir.md`, 3.1); so is a value of another type, naming the key
  and what it must be.
- **`line` fills two lines at most:** it is shown over the way's path
  in a box that always holds two lines, so that switching ways moves
  nothing, and 160 bytes fill two at that pane's measure, 560 px of 14
  px IBM Plex Sans at line height 1.55 (draft-11's request, 2026-12-01).
  An empty line, or one holding a control character, is a fault
  wherever it stands, ``FILE:LINE: `line`: 1 to 160 bytes of text with
  no control character``. One past 160 bytes is a fault only in a way's
  file the tree it is laid on lacks byte for byte (`temper-dir.md`, 8),
  so only a change that writes the file is refused for it:
  ``.temper/ways/NAME.toml:3: `line` is 171 bytes; at most 160``.
  Anywhere else it reads cut, the value every reader gives (7): its
  longest prefix of at most 157 bytes ending at a character's end, then
  `…`, 160 bytes in all. A file that landed with a longer line, valid
  before, so keeps reading (11).

## 3. A task's recipe

`[tasks.NAME]`. Its `executor` says what it is, and what else it may
hold:

| Member | For | Its value | Absent |
|---|---|---|---|
| `executor` | every recipe | `"change"`, `"gathering"`, `"person"`, or a table for an agent (3.1) | a fault |
| `contract` | an agent, a person | `"report"`, `"verdict"` or `"change"`; a person's not `"change"` | an agent's `"report"`, a person's `"verdict"` |
| `labels` | a person's verdict | 1 to 8 names, none twice | `["approve", "request-changes"]` |
| `holds` | an agent or a gathering | `["branch"]` or `[]`; `["copy"]` in `[chat]` alone (6.1) | `[]` |
| `conversation` | an agent | a boolean | `false` |
| `delegates` | an agent | a table: each key a recipe of the way, its value `{ at_most = N }` or `{}`, N a whole number to 4,294,967,295 | none |
| `wakes` | an agent | an array of `results`, `questions`, `news`, `words` and `timers`, none twice | the charter's wake policy |
| `budget` | every recipe | an amount in the deployment's unit, as a start's `--budget` takes it (`../client/ctl/areas-goals.md`) | the layers' (`../domain/ways/README.md`, 3) |
| `deadline` | every recipe | whole seconds from its start, 60 to 31,536,000 | the layers' |
| `priority` | a tracked agent or person, a gathering (3.2); a change, its own place in its queue (4.1) | a whole number, 0 to 4,294,967,295 | the layers' |
| `tracked` | an agent, a person | a boolean | derived (3.2) |
| `lens` | a gate, an agent with `contract = "verdict"` | what its review judges by: UTF-8, 1 to 120 bytes, no control character | none |
| `advisory` | a gate | a boolean: `true`, its verdict only advises | `false`, blocking |
| `freshness` | a gate | `"exact"` or `"clean"`, the heads its verdict counts at, as a landing rule's gate's (`../domain/forge/change/gates.md`, 1) | `"clean"` |
| `lands`, `into`, `landing`, `gates`, `share`, `catch_up` | an agent or a gathering holding a branch | 4.2 | 4.2 |
| `gathers` | a gathering | a recipe of the way | a fault |
| `into`, `producer`, `gates`, `landing`, `questions`, `share` | a change | 4.1 | 4.1 |

A member a row gives to another executor than the recipe's is a fault
naming both: ``.temper/ways/fast.toml:9: `gathers`: only a gathering
gathers; `build` is an agent``.

### 3.1 An agent's executor

| Key | Its value | Absent |
|---|---|---|
| `agent` | a charter's name; or a table `{ instructions = [FILE, ...], parts = [{ on = [REASON, ...], file = FILE }, ...] }` composing one charter in place | a fault |
| `settings` | the name of the deployment's charter whose settings it runs by | the named charter's own `settings`; for a composed one, its first file's |
| `model` | a model by its name in the deployment's catalogue: UTF-8, 1 to 128 bytes, no control character | its settings charter's first model |
| `effort` | one of that model's efforts by its name: UTF-8, 1 to 32 bytes, no control character | the charter's effort for the model, else the model's default |
| `speed` | one of that model's speeds by its name, or `standard`: UTF-8, 1 to 32 bytes, no colon and no control character (`../draft/archive/model-speeds.md`, 4) | the charter's speed for the model, else the model's default, else standard |
| `sub_agents` | an array of at most 8 tables `{ model, effort, speed }`, each member as above and `model` required, no model twice: the models its runs' sub-agents may use | none |
| `later` | a table of `model`, `effort`, `speed` and `sub_agents`, each as above, for every run after its first activation's (jig's `domain/tasks/README.md`, 3) | none: every run takes the one choice |

- **A charter's name** is a project's charter file `.temper/charters/NAME.md`
  in a project's way, or the deployment's charter of that name in a
  stock way (8).
- **Composed in place:** `instructions` names 1 to 8 charter files,
  their instructions joined in order; `parts` names 0 to 16, each the
  file's instructions as one part, selected by `on`, reasons named as
  jig names them (`jig/docs/design/domain/tasks/messages.md`, 6). Each
  FILE is a project's charter file, by its name. The charter it makes is
  `../domain/ways/README.md`, 5's.
- **Models by the catalogue's names** (`../draft/ways-recipes.md`, 2):
  `effort` and `speed` are the main model's, the recipe's `model` or
  else its settings charter's first; in `later`, `later`'s own. A
  sub-agent's are its own model's. A key of another type or past its
  bytes is a fault, naming the key and what it must be:
  ``.temper/ways/hotfix.toml:7: `speed`: a speed's name is 1 to 32
  bytes with no colon``.
- **Judged by their form alone:** a model the deployment's catalogue
  lacks, one the settings charter doesn't offer, and an effort or a
  speed the model doesn't declare are no fault. Each is dropped where a
  task is made, and `way list` says so (`../domain/ways/README.md`, 3).
  The judgement runs on the deployment that reads the home, while a
  repository's ways run on any deployment that adopts it: a model one
  deployment lacks would refuse a file another runs whole.

### 3.2 Derived, and agreeing with itself

- **Derived:** an agent holding a branch is tracked and ended by its
  closer (`../domain/forge/branches-closer.md`, 1); the chat, `[chat]`'s
  agent holding a copy, is in a conversation, listed and untracked,
  with no closer, and its runs are Finite in conversation
  (`../domain/copies/README.md`, 3); any other agent in a
  conversation is listed and ended by its requester; any other agent or
  person is ended by its result; a gathering is tracked, as template 8
  is (`../domain/milestones.md`, 2), and ended by its requester, one
  holding a branch by the goal closer too, made once its requester has
  concluded it and nothing of it lives
  (`jig/docs/design/domain/tasks/gatherings.md`, 3;
  `../domain/milestones.md`, 12); a change is not tracked. `tracked` left out is `true` for an agent
  holding a branch and `false` for any other agent or person; `tracked
  = false` on one holding a branch, and `tracked = true` on one holding a
  copy, are faults.
- **Refused as contradicting** (`../draft/ways-recipes.md`, 2): `lands`
  or `catch_up` without `holds = ["branch"]`; a conversation holding a
  branch; `into = "parent"` on a gathering's branch, since a gathering
  is a party's root with no parent; a gathering holding a branch whose
  `gathers` recipe doesn't land into it, a change or a branch with
  `into = "parent"`, since its branch would take nothing;
  `holds = ["copy"]` in a way's file, since a copy is the chat's
  (6.1): ``.temper/ways/pair.toml:12: `holds`: a copy is the chat's
  alone, `[chat]` in ways.toml``; `offers`, a member no longer read,
  since a chat offers the project's ways that take something (4.4):
  ``.temper/ways/pair.toml:13: `offers`: a chat's exits are the ways
  `offer` names that have `takes` ``; the way's `takes` breaking 4.4's
  rules; a change whose `producer` is `"handed"` that isn't its way's
  `start`, whose way's `takes` isn't `["diff"]`, or whose `into` isn't
  `"base"`; `gathers`
  anywhere but a gathering; a change's `producer` naming a recipe that
  isn't an agent with `contract = "change"`; a `gates` entry naming one
  that isn't an agent with `contract = "verdict"`, or one with `labels`;
  a recipe with `contract = "change"` that no change names as its
  producer; `lens`, `advisory` or `freshness` on a recipe that isn't an
  agent with `contract = "verdict"`, or on one no change's or branch's
  `gates` names; `delegates` or `gathers` naming a recipe not in the
  file, or a change's producer or gate; a change, or a branch, with
  `into = "parent"` that a recipe holding no branch starts or gathers,
  or that is the way's `start`; `later` on a recipe a change
  names as its producer or among its gates, whose agents take one choice
  at every run (`../domain/agent/tools-change.md`, 1); `priority` on an agent or a
  person that isn't tracked, as written or derived, since only tracked
  work has a priority (`../domain/ways/README.md`, 3):
  ``.temper/ways/fast.toml:12: `priority`: only tracked work has a
  priority; `review` isn't tracked``.
- **Every value of `takes` is read** (4.4), each by its placement rule;
  none is refused by name.

### 3.3 The guardrails

`../draft/ways-recipes.md`, 1, as the reader checks them:

- **At most 8 recipes,** and **a tree at most 4 deep:** from `start`, the
  first level, along `delegates` and `gathers` alone; a change's
  producer and gates are its procedure's, no level (`../draft/ways-recipes.md`,
  2). A cycle is deeper than 4. The reader refuses a file with an
  overfull recipe, gate-recipe, path-set or rule table (6), naming the
  table and its bound.
- **Executors, contracts, holdings and procedures are temper's:** the
  table of 3 and no other.
- **A gate is an agent with a verdict; an approval is a person's on the
  forge** (4.3): no agent's recipe meets one.
- **Words in charters, figures in settings:** a recipe names a charter,
  its settings charter and the catalogue's models, by name (3.1); never
  a charter's words, a model's figures (its prices, its speeds) or a
  grant, which the catalogue and the policy hold.

## 4. Changes, branches and landing

### 4.1 A change

`executor = "change"`, temper's change procedure:

| Member | Its value | Absent |
|---|---|---|
| `into` | `"parent"`, the branch its starter holds; `"base"`, the repository's landing branch | `"base"` |
| `producer` | an agent recipe with `contract = "change"`; or `"handed"`, code handed in at the start of a way that takes `diff` (4.4) | a fault |
| `gates` | an array of agent recipes with `contract = "verdict"`, none twice; `[]` none | the defaults' for its `into` (6) |
| `landing` | 4.3 | the defaults' for its `into` |
| `questions` | `"up"` or `"none"`, how its producer's questions travel | the defaults' |
| `priority` | its own place in its queue, as 3's (`../domain/forge/queues.md`) | the layers' (`../domain/ways/README.md`, 3), else its goal's, as a change of no way |
| `share` | 4.5 | none: it packs as today |

### 4.2 A branch

An agent or a gathering with `holds = ["branch"]` lands its branch
whole by temper's closer (`../domain/forge/branches-closer.md`):

| Member | Its value | Absent |
|---|---|---|
| `lands` | `"whole"` | `"whole"` |
| `into` | `"parent"` or `"base"`, as a change's; a gathering's `"base"` alone | `"base"` |
| `gates`, `landing` | as a change's, for the branch's landing | the defaults' for its `into` |
| `share` | 4.5, for the branch's landing | none |
| `catch_up` | `"when-needed"`, a catch-up only where one is asked for, by its holder's call or its closer's; or `"after-each-landing"`, one temper makes after each landing into the branch's base (`../domain/forge/updates.md`, 1) | `"when-needed"` |

- **A branch's base** is where it lands: the repository's landing
  branch for `into = "base"`, the branch its parent holds for
  `"parent"`. It is made at its base's tip, and its catch-ups take its
  base's (`../domain/forge/branches.md`, 1).
- **A gathering's branch** is its goals' landing branch: each task it
  gathers lands into it, and its closer lands it whole once it is
  concluded and nothing of it lives (`../domain/milestones.md`, 12).
- **A branch's `priority`** is its holder's own, a tracked agent's or a
  gathering's (3), which its landing follows as a goal's change does: a
  branch's landing has no priority of its own.

### 4.3 `landing`

A table of `ci` and `up_to_date`, booleans, and `approvals`, an array
of at most 4 tables `{ role, people, freshness }`:

- `role`: `"owner"`, the stock's role 0, or a whole number, a project
  role's number (`configuration/settings-kinds.md`, 1); a role's names
  beyond `owner` are the pages' pass's (`../draft/ways-temper-dir.md`, 3).
  No role twice.
- `people`: 1 to 16. `freshness`: `"exact"` or `"clean"`, left out
  `"clean"`, as a landing rule's approval's.
- A member left out takes the layer below (`../domain/ways/README.md`,
  3); a `landing` table written whole still leaves the members it omits
  to the layer below.

### 4.4 What a way takes

`takes` (2) says what a way's start reads from any door
(`../draft/ways-only.md`, 4.5). The chat's exits are the offered ways
with nonempty `takes`, in `offer` order (`temper-dir.md`, 3.1).

| Value | What the way's work gets |
|---|---|
| `diff` | the code handed in lands under the change recipe: an offer's commit, a pushed branch's head or the files Save writes |
| `documents` | the chat's documents at the offer's commit of them: an agent's or each gathered goal's own documents start there; a change's agents read them, read-only (`../domain/documents/README.md`, 2 and 5) |
| `branch` | its work's branch starts at the commit handed in (`../domain/copies/offers.md`, 3.2) |
| `words` | the offer's title and body, as its request; a way without `words` gets the title alone |

- **Each door hands in what it holds.** Accept hands in the named offer
  (`../domain/copies/offers.md`, 3); `work start --from` hands in a
  repository branch as `diff` if taken, otherwise as `branch`. It gives
  no documents. Save hands in the files its batch writes as `diff`. A
  run gives words alone. Outside an accept, words are the request's,
  whether or not `takes` names `words`.
- **What combines:** `diff` alone on a handed change's way, elsewhere
  with `words`, `documents` or both: a delegate exit that lands first;
  `branch` with `words` or `documents`, never with `diff`; `words` and
  `documents` with each other. A fault names both:
  ``.temper/ways/land.toml:6: `takes`: `diff` on a handed change takes
  nothing beside it, so `words` can't join it``,
  ``.temper/ways/goal.toml:4: `takes`: `diff` lands before the work
  starts, so `branch` can't join it``.
- **Where each may stand:** `diff` alone only on a way whose `start` is
  a change with `producer = "handed"`, beside others where `offer`
  names a landing exit; `branch` only on one whose start
  holds a branch; `documents` only on one whose start is an agent, a
  gathering, or a change whose producer is an agent:
  ``.temper/ways/fast.toml:5: `takes`: `diff` alone needs a start that
  is a handed change; `build` is an agent``,
  ``.temper/ways/milestone.toml:4: `takes`: `diff` on a delegate exit
  lands through the project's landing exit, and `ways.toml` offers
  none``, ``.temper/ways/fast.toml:5:
  `takes`: `documents` needs a start that is an agent, a gathering or a
  change an agent produces; `land` is a handed change``. A handed change
  whose way doesn't take `diff` is refused (3.2).
- **Only a start an accept makes:** an accept starts a goal from an
  agent, a change, or a milestone from a gathering
  (`../domain/copies/offers.md`, 3.2 and 3.3), never a person, so a way
  whose start is a person takes nothing, one fault at `takes`' line in
  place of its values' own: ``.temper/ways/ask.toml:4: `takes`: an
  accept can't start a person, so no chat offers this way; `ask` is a
  person``. As `line`'s length (2), it is a fault only in a way's file
  the tree it is laid on lacks byte for byte (`temper-dir.md`, 8), so
  only a change that writes the file is refused for it; anywhere else
  the way reads with no `takes`, the value every reader gives (7), so it
  is no exit, and a file that landed with it keeps reading (11).
- **Several ways may take `diff`.** Each needs code to start. The first
  landing exit in `offer` order is the project's: Save and `work start
  --from` naming no way take it, and a delegate exit taking `diff` lands
  an offer's commit or `--from`'s head through it
  (`../domain/copies/offers.md`, 3.4).
  No-code defaults, and the ways a standing role's brief lists for its
  `start`, skip all of them. Neither delivery nor accept guesses a name.

### 4.5 `share`

How a change, or a branch's landing, shares a landing in a project that
lands by turn (`../domain/landing-share.md`). A table, each member left
out leaving the layer below:

| Member | Its value | Absent |
|---|---|---|
| `alone` | a boolean: `true`, a landing of its own | `false` |
| `with` | 1 to 16 ways' names (`temper-dir.md`, 4), none twice: the ways whose changes may share its landing, its own only where named | every change, of any way or of none |
| `at_most` | a whole number, 1 to 65,535, as `batch` (`configuration/engine.md`): the most changes its landing holds | the project's `batch` |
| `combine` | `"merge"` or `"squash"`: how its own prefix is made | the train's `combine` |

- **Refused as contradicting:** `alone = true` beside `with` or
  `at_most`, ``.temper/ways/nightly.toml:14: `share`: `alone` lands on
  its own; `with` and `at_most` share a landing``; an empty table.
- **Each name in `with`** is a way of the tree, judged with its charters
  (9).
- **The floor bounds it:** `batch`, `landing_members` and `by` hold
  whatever a share says; it only narrows a landing
  (`../domain/landing-share.md`, 2). Into a branch a task holds, a
  landing takes one unit, so only `combine` applies there.

## 5. `[reaches]`

What reaches the work's requester, written out
(`../domain/forge/attention.md`, 6):

- **Its kinds:** `wording`, `retry`, `implementation`, `tests`,
  `dependency`, `departure` and `findings`, each `"decide"`, `"ask"` or
  `"must-ask"`. Wherever a file writes a class (here and 6), the reader
  takes `"ask-away"`, the class's former word, as `"must-ask"`, silently
  (`../draft/autonomy-dial.md`, 3.2); the format stays 1.
- **`[[reaches.narrow]]`:** each `{ kind, words, class }`, words UTF-8 of
  1 to 120 bytes, no control character, as a classes table's worded
  item; at most 13.
- **Present, it is whole:** a kind it leaves out is `"must-ask"`, so a
  table present and empty asks everything. Absent, the
  way takes the defaults' (6). Money, irreversible acts, rules and other
  always wait, and the path sets' classes stay the floor's: a way's file
  names neither.

## 6. `ways.toml`'s defaults

`ways.toml` (`temper-dir.md`, 3.1) gains two tables at format 1:

- **`[defaults]`**, what every way takes where it says none
  (`../draft/ways.md`, 5.3):
  - `landing = { base = LANDING, held = LANDING }`, each as 4.3: for
    changes and branches into the repository's landing branch, and into
    a branch a task holds;
  - `gates = { base = [NAME, ...], held = [NAME, ...] }`, each NAME a
    recipe of `ways.toml`'s `[tasks]`;
  - `[defaults.reaches]`, a classes table as 5;
  - `questions`, as 4.1;
  - `[[defaults.sets]]`, at most 6, each `{ name, patterns, reaches }`:
    a name (`temper-dir.md`, 4), unique; 1 to 6 patterns of at most 80
    bytes, well formed (`../domain/forge/attention.md`, 6); and
    `reaches`, a class as 5's, which a choice touching the set takes at
    least, whatever its kind and its way, left out for a set that
    serves `[[defaults.rules]]` alone;
  - `[[defaults.rules]]`, at most 8, each `{ sets, unless_only, ci,
    up_to_date, gates, approvals }`: `sets` 1 to 6 names of
    `[[defaults.sets]]`; `unless_only` a boolean, left out `false`; and
    at least one of the rest, as 4.3 and `gates` as above. A rule adds
    what it says to every change touching one of its sets; with
    `unless_only = true`, to every change but one touching only its sets
    ("CI unless only documentation"), a form the floor's rules don't
    have (`../draft/ways.md`, 5.3);
  - `combine = { main = METHOD, other = METHOD }`, each METHOD `"merge"`
    or `"squash"`: the project's combine, how a train combines its
    members, `main` for the trains into a repository's landing branch and
    `other` for those into any other branch, the default a change's
    `share.combine` narrows (4.5; `../domain/landing-share.md`, 4).
    Present, it holds the project's combine whole: a member it leaves
    out takes its default, `main` `"merge"` and `other` `"squash"`,
    never kind 4's. Absent, the project's combine is kind 4's
    (`../domain/landing-settings.md`, 1.1), as before. Its members are
    judged as kind 4's are, by their names alone:
    ``.temper/ways.toml:9: `combine.main`: `merge` or `squash` ``; any
    other member is an unknown key (`temper-dir.md`, 3.1). It is read
    from the home's last good revision in each decision that makes a
    train's prepare request (`../domain/landing-prepare.md`, 1.2), never
    at a start, and the stock's defaults hold none
    (`../draft/archive/temper-dir-settings.md`, 3.2 and 4.3).
- **`[tasks]`**, at most 8 gate recipes, each an agent with `contract =
  "verdict"`, its `lens`, `advisory` and `freshness` as a way's gate's
  (3), and no other member, its `agent` a charter's name and never
  composed in place, its models as 3.1's but `later`, as a change's
  gate's (3.2), named as a way's tasks are. Only `[defaults]`
  names them.
- **The stock's defaults,** where `ways.toml` says none, or where the
  repository has none: `landing.base` CI and up to date, `landing.held`
  neither, no approval; `gates.base` the stock review, a recipe
  `{ executor = { agent = "reviewer" }, contract = "verdict" }` named
  `review`, `gates.held` none; the stock classes
  (`../domain/forge/attention.md`, 6); `questions = "up"`; no sets and
  no rules (`../draft/ways.md`, 5.3).

### 6.1 `[chat]`

The chat's recipe (`../draft/one-door.md`, 7): the agent `temper ctl
chat start` starts, holding a copy, whose exits are the project's ways
(4.4; `../domain/copies/README.md`). It is no way: it has no file of its
own, no `start`, no `[reaches]` and no name a start can give.

- **Its members** are an agent recipe's (3, 3.1): `executor`,
  `contract`, `holds`, `conversation`, `wakes`, `budget` and `deadline`.
  `holds = ["copy"]` and `conversation = true` are required, and
  `contract` is `"report"` where written. Any other member of 3 is a
  fault naming it: ``.temper/ways.toml:9: `delegates`: the chat starts
  nothing; its exits are offers``; so are `tracked = true` and
  `priority`, since the chat is untracked.
- **Its charter** is a project charter file's in a project's
  `ways.toml`, judged as a way's agent's (9): `[chat]` written with
  `agent = "chat"` needs `.temper/charters/chat.md`.
- **Left out,** the chat's recipe is the stock's (8), in a project with
  its own `ways.toml` too, its charter `chat` then the project's
  `.temper/charters/chat.md` where its set holds one; where it holds
  none, the judgement says nothing and a `chat start` is refused, naming
  the file (`../domain/ways/README.md`, 2), since a project's ways never
  run the stock's words (`../draft/ways-charters.md`, 1) and a
  `ways.toml` written before `[chat]` existed must still judge as it did.

## 7. One reader

- **The values:** the reader gives a way's file as its recipes, each
  member as written or left out, and its `takes`; and `ways.toml` as its
  offer, its defaults per command, its `[defaults]` and `[tasks]`, and
  its `[chat]`, the stock's where left out. Leaving out
  stays leaving out: the layers fill it (`../domain/ways/README.md`, 3).
- **An exit's kind,** landing or delegate (4.4), is the reader's to say,
  from a way's values, so that the judgement, the resolution, a chat's
  delivery and its reads tell them apart by one function.
- **Its callers:** the judgement (`temper-dir.md`, 8), the engine's
  resolution of a way at a repository revision
  (`../domain/ways/README.md`, 4), the stock ways (8), and `temper ctl
  way copy` (`../client/ctl/ways.md`); for a role's grant (7.2), the
  engine's checks of a role's acts and `temper ctl role start`.
- **A revision's files always read:** the revision took them judged
  (`../domain/forge/temper-dir.md`, 3), so a file that doesn't read at
  resolution is the build's fault, logged naming the file, and the start
  is refused as the way not resolving.

### 7.1 Written for a work's record

The texts a work's recipes keep for temper (`../domain/ways/README.md`,
6), written by the resolution alone, every member present, and read
back by the same reader to the same values:

- **A classes table:** a `[reaches]` table (5) written whole, each of
  the seven kinds at its class, then each narrow item in order. Its
  narrow items run to a table's bound of items, 20, not a way's 13, so
  that a record written from a table of 20 reads back whole. The table
  is the work's alone, never sent or stored as a project's classes.
- **A recipe's models,** for an agent recipe whose executor names any of
  3.1's model keys, and for no other: TOML holding `model`, `effort` and
  `speed`, each `[[sub_agents]]` in order, then `[later]` with its own,
  each as the executor writes it and left out where it does. Names stay
  names: the text is resolved against the catalogue at each creation,
  never when it is written (`../domain/ways/README.md`, 3).
- **A change text,** what a change of the work, or a branch's landing,
  takes from its recipe: TOML holding
  - `into`, as 4.1, and `questions`;
  - `[producer]`, a change's alone, `{ charter, scope }` as a gate's
    below, its producer recipe's charter, then that recipe's `model`,
    `effort`, `speed` and `[[producer.sub_agents]]`, as a recipe's
    models above, where its executor names them, and a handed change instead
    holds `handed = true`, read as false where left out;
  - `landing`, as 4.3, `ci`, `up_to_date` and `approvals` each written;
  - `[[gates]]`, each `{ from, name, charter, scope, path_only,
    advisory, freshness, lens }`:
    `from` `"way"` or `"defaults"`, so a way's gate and a default's of
    one name are two; `name` its recipe's; `charter` the charter's name,
    and `scope` `"project"`, a charter of the work's set, `"deployment"`,
    the deployment's charter, or `"composed"`, the set's charter composed
    for the way and this recipe (`../domain/ways/README.md`, 5);
    `path_only = true`, written only where true and read as false where
    left out, for a default's gate that only a rule below adds: it runs
    only where a rule naming it covers the change. A default's gate the
    landing's `gates` name and a rule names too is one gate, not
    `path_only`. `path_only` on a gate from `"way"`, or on one no rule
    names, is a fault;
    `advisory = true`, written only where true and read as false where
    left out; `freshness`, `"exact"` or `"clean"`, always written, and
    read as `"exact"` where left out, since every way's gate was judged
    at its exact head before a recipe could say otherwise; and `lens`,
    its recipe's, written only where it has one, as a TOML string whose
    bytes read back the same. Each entry also holds its recipe's `model`,
    `effort`, `speed` and `sub_agents`, as the producer's, where its
    executor names them; `later` in either is a fault;
  - `[[rules]]`, each a default rule with its sets' patterns written in:
    `{ patterns, unless_only, ci, up_to_date, approvals, gates }`, its
    `gates` the names of `[[gates]]` entries from `"defaults"`, and
    `unless_only = true` written only where true and read as false where
    left out;
  - `priority`, a change's alone, its own place in its queue: the
    start's `--priority` where the change is the work's start recipe,
    else its recipe's (`../domain/ways/README.md`, 3); written only
    where one is set, and read as none where left out;
  - `[share]`, as 4.5, written only where the recipe has one, each
    member only where the recipe writes it, `alone` only where true;
    read as no share where left out;
  - `catch_up`, a branch's alone, as 4.2, written only where it is
    `"after-each-landing"`, and read as `"when-needed"` where left out;
    a change's text never holds it.
- **Kept reading** as format 1's files are (`temper-dir.md`, 7): a
  record written by one build is read by every later one.

### 7.2 A role's grant

A standing role's grant (`../domain/ways/README.md`, 10) is lines of
its spec's words, read by the same reader wherever they stand there,
each a whole line from its first byte:

- **`Ways: NAME, NAME`:** 1 to 16 ways' names (`temper-dir.md`, 4),
  none twice, separated by commas, the spaces around each name ignored.
- **`May set: VALUE, ...`** and **`May tighten: VALUE, ...`:** each 1 to
  8 of `ci`, `up_to_date`, `approvals`, `llm`, `producer`, `questions`,
  `priority` and `deadline`, separated as `Ways:`'s are; `May tighten:`
  names only `ci`, `up_to_date` and `approvals`; no value twice, in one
  line or across both.
- **Each line at most once.** Words with no `Ways:` line hold no grant,
  and a `May` line without one is a fault.
- **A fault** names the line by its number in the words, from 1, and
  why, as 9's do: ``line 6: `May tighten:` names `llm`, which only `May
  set:` gives``.
- **Written** by `temper ctl role start` (`../client/ctl/tools-acts.md`,
  1) after the words and a blank line: `Ways:`, then `May set:` and `May
  tighten:` where each names any, in that order, names in the order
  given, joined by a comma and a space, each line ending in a line feed;
  read back to the same values.
- **Kept reading:** every later build reads these lines; a value a later
  design adds is a fault to a build before it, which refuses the role's
  starts naming the line.

### 7.3 Its names

- **One table of the names the reader takes,** from
  `../draft/ways-recipes.md`, 5: for each place, a way's file and its
  `takes`, a recipe,
  an agent's executor and its sub-agents and `later`, a change, a
  branch, a `landing` and its approvals, a `share`, `[reaches]` and its narrow
  items, `ways.toml`, its `default`, `[defaults]`, a default set and
  rule, `[tasks]` and `[chat]`, and a role's grant's lines and values (7.2), a row
  a name: the executors it is for, its values and bound, what leaving it
  out means, a line on what it does, and who else sets the value, by the
  layers (`../domain/ways/README.md`, 3), its text documentation
  (`documentation.md`, 2.3).
- **The reader takes a name only through it:** wherever it refuses an
  unknown key or value, it refuses one the table lacks for that place, in
  the same words, so a name the reader takes is a row. Every fault, its
  words and its order stay as 9 gives them. A member 3.2 names as a
  later build's keeps its own refusal and is no row until a build reads
  it.
- **Rendered** as the reference page `way-file` (`documentation.md`, 8),
  from which Ask temper proposes a way (`way-gallery.md`, 3).

## 8. The stock ways

- **Files in temper's build,** `land.toml`, `change.toml`, `goal.toml`
  and `milestone.toml`, offered in that order, each named for what it
  makes (`../draft/ways-only.md`, 3.2), with a `headline` and a `line`,
  and the stock's `[chat]`. The three but `land` write out `[reaches]`:
  `wording`, `retry` and `tests` at `"decide"`, the rest at `"ask"`, and
  a narrow item of `findings` at `"decide"`, "routine repairs after
  landing". `change`, headline "Change", is Hand it over renamed: its
  change takes `gates = ["review"]` and its own `review` recipe. `goal`,
  headline "Goal" and line "Build one goal on its own branch and land it
  when done.", is fabrig's own `goal.toml` with no model: its start an
  agent of charter `goal` holding a branch that lands whole into `base`,
  CI and up to date, delegating `change`, a change `into = "parent"`
  that `build`, an `implementer`, produces. `milestone` gathers such a
  goal, landing `into = "base"` with `gates = []`; its change lands
  `into = "parent"`.
- **`land`,** the stock way taking `diff`, is `../draft/one-door.md`, 7's
  file whole: `headline = "Land what you and the agent made"`, `line =
  "The change you made together, checked by CI, lands in main."`,
  `start = "land"` and `takes = ["diff"]`; its one recipe, `land`, a
  change `into = "base"`, `producer = "handed"`, `gates = []` and
  `landing = { ci = true, up_to_date = true }`; its `[reaches]` present
  and empty, so that every decision asks, whatever the dial. `change`,
  `goal` and `milestone` take `["words", "documents"]`
  (`../draft/one-door.md`, 4.2), so all three are a chat's delegate
  exits, offered in that order after `land`, and started directly too;
  the stock's default is `change` (`temper-dir.md`, 3.1).
- **The stock `[chat]`:** `executor = { agent = "chat" }`, `contract =
  "report"`, `holds = ["copy"]` and `conversation = true`, with no model.
- **Their charters are the deployment's,** by name (3.1): `implementer`,
  `reviewer`, `goal` and `chat` (`configuration/stock.md`, 2).
- **Judged in the build's tests,** against the stock's charters, with no
  fault; `way copy` writes them (`../client/ctl/ways.md`).
- **The gallery's first entries** (`way-gallery.md`, 2), one text each.

## 9. What the judgement adds

In `temper-dir.md`, 8's order, a file's lines in order:

- **`ways.toml`:** `[defaults]`' and `[tasks]`' keys and values (6),
  `[chat]`'s members (6.1), then `default`: a way's name,
  ``.temper/ways.toml:3: `default`: a way's name``, never one taking
  `diff`, ``.temper/ways.toml:3: `default` names `land`, which needs
  code handed in``; a table there is not read (`temper-dir.md`, 3.1).
- **Each way's file:** its keys (2), `line`'s length among them where
  the tree it is laid on lacks the file, each recipe's members (3, 4), the
  recipes agreeing (3.2), its `takes` (4.4), on a person's start alike
  where that tree lacks the file, the guardrails (3.3), then
  its charters, and `[chat]`'s in `ways.toml` likewise: each
  charter a recipe names, and each composed file, a charter file of the
  tree, ``.temper/ways/milestone.toml:22: `careful-implementer` has no
  file: .temper/charters/careful-implementer.md``, since a project's way
  never runs the stock's words (`../draft/ways-charters.md`, 1); and
  each `settings` a charter the deployment offers, as a charter file's
  is (`temper-dir.md`, 8); then each way a `share`'s `with` names, a
  way's file of the tree, ``.temper/ways/night-batch.toml:24:
  `share.with` names `nightly`, which has no file:
  .temper/ways/nightly.toml``. No model is judged against the catalogue
  (3.1).
- **Each nested path,** past the judgement, by every caller alike
  (`temper-dir.md`, 8), a batch drawn before it's written among them
  (`../domain/forge/temper-dir.md`, 4.1): for each recipe of a way's file whose branch
  lands into its parent's, the path of work through it, derived over
  the project's floor as held then and the tree's own defaults
  (`../domain/forge/change/branch-path.md`, 2.1), within 32 stops:
  ``.temper/ways/milestone.toml: `goal`'s path into its parent's branch
  takes 33 stops; a nested path holds at most 32``. A way with no such
  recipe is judged as before.

## 10. Testing

Focused, with fuzzy where it says, in the reader's crate.

- **Every fault** of 2 to 9: a table of files, one per fault, its words
  and line.
- **`line`'s bound** (2): 160 bytes read whole; 161 refused with its
  line in a file laid on nothing and in one the tree it is laid on holds
  otherwise, and read cut with no fault in one it holds byte for byte
  and in a tree laid on itself; a character across byte 157 left whole
  out of the cut; an empty line and a control character refused either
  way. Fuzzy: any line past 160 bytes reads as at most 160 bytes of
  UTF-8, a prefix of it then `…`.
- **Every member** of 3 and 4 read as written and left out, and the
  derived flags of 3.2; a gate's `lens`, `advisory` and `freshness` in a
  way's file and in `ways.toml`'s `[tasks]`, and a rule's
  `unless_only`.
- **The change text** (7.1): each gate's and rule's new members written
  and read back to the same values, and a text written without them
  read as blocking, `"exact"`, no lens and not `unless_only`.
- **The stock ways** read and judge with no fault against the stock's
  charters, in 8's order, and their recipes and the stock `[chat]`'s are
  8's.
- **`takes` and the exits** (4.4): each value read where it may stand,
  `documents` on an agent's, a gathering's and an agent-produced
  change's start; each combination and placement fault with its line;
  `takes` on a person's start refused at its line where the file is
  laid on nothing or the tree it is laid on holds it otherwise, and read
  with no `takes`, no fault and no exit where that tree holds it byte
  for byte or is itself; a handed change without `diff` refused; two
  ways taking `diff` offered with no fault; either named as `default`
  refused; the inputs of each stock way and of a project's own.
- **`[chat]`** (6.1): read as written and left out; each member's fault,
  `holds` and `conversation` missing among them; `holds = ["copy"]` and
  `offers` in a way's file refused with their lines; a `[default]`
  table, `default.chat` in it, read as none; a `ways.toml` with no `[chat]` and no
  `.temper/charters/chat.md` judged with no fault; a handed change's
  text written and read back.
- **The fixtures:** `../../../crates/temper-protocol-temper-dir/formats/ways/1/` reads with no
  fault; `temper-dir/1/`, written before a way's members were read,
  reads with the faults this reader names for it, its words pinned
  (`temper-dir.md`, 7).
- **Fuzzy:** any way's file within the bounds is judged within them and
  the same twice; a good file with one member changed to a fault's form
  is judged with that fault.
- **A role's grant** (7.2): each fault, its words and line; the lines
  found among other words; fuzzy, any grant within the bounds written
  and read back to the same values.
- **The names** (7.3): every row's name read in its place with no fault
  of an unknown name; the page `way-file` equal to the table's
  rendering, within the reference bound.
- **Models** (3.1): each key read as written and left out, in an
  executor, a sub-agent and `later`; each form's fault (bytes, a colon
  in a speed, a ninth sub-agent, a model twice among them, `later`
  within `later`, `later` on a producer, a gate or a `[tasks]` gate); a
  model no catalogue holds judged with no fault; a recipe's models text
  and a change text with a producer's and a gate's models read back to
  the same values, fuzzy over any choice within the bounds.
- **A share and a change's priority** (4.1, 4.2, 4.5): each member read
  as written and left out, on a change and on a branch; each fault (a
  member on another executor, `alone` beside `with` or `at_most`, an
  empty table, a name twice, a seventeenth name, `at_most` 0 or past
  65,535, a `with` naming no way of the tree); a change text with and
  without them read back to the same values, fuzzy over any share and
  priority within the bounds.
- **`[defaults] combine`** (6): each member read as written and left
  out, and the table absent; each member's fault and an unknown member
  with their lines.
- **A gathering's branch and `catch_up`** (4.2): `holds = ["branch"]`
  on a gathering and each branch member there, and `catch_up` on an
  agent's branch and a gathering's, read as written and left out; each
  fault of 3.2 they bring with its line (a copy on a gathering,
  `into = "parent"` on a gathering, a gathering holding a branch that
  gathers what doesn't land into it, a branch with `into = "parent"`
  started or gathered by a recipe holding none, `catch_up` without a
  branch, a value other than the two); a branch's change text with and
  without `catch_up` read back to the same values.

## 11. Upgrades

- **No format moves:** every key here is format 1's, read first by this
  build. A build before it refuses `[defaults]` and `[tasks]` in
  `ways.toml` as unknown keys (`temper-dir.md`, 3.1), so the last good
  revision holds there; it judged nothing of a way's file but its
  `format`, and no project's work read one.
- **Models, the same:** 3.1's model keys are format 1's, read first by
  the build of W6 (`../draft/ways.execution.md`); a build before it
  refuses each by name, so its last good revision holds. A recipe's
  models text and a change text's models are written only by that build;
  a record written before it holds neither, and reads as choosing none.
- **A gate's `lens`, `advisory` and `freshness`, and a rule's
  `unless_only`,** are format 1's too: the build before the one reading
  them refuses each by name (3.2, 6), so a project landing one keeps its
  last good revision on that build. A change text the build before
  wrote, holding none of them, reads as that build judged it (7.1).
- **`share` and a change's `priority`** are format 1's too, read first by
  the build of W12; the build before refused each by name as a later
  build's, so its last good revision holds. A change text written before holds neither,
  and reads as no share and no priority of its own.
- **A gathering's `holds` and `catch_up`** are format 1's too, read
  first by the build of W13; the build before refused each by name as a
  later build's, so its last good revision holds. A change text written
  before holds no `catch_up`, and reads as `"when-needed"`. A branch
  with `into = "parent"` that a recipe holding no branch starts or
  gathers, which the build before took and whose landing its closer
  then held for want of a parent's branch, is a fault from this build:
  a project's revision holding one stays its last good revision.
- **dev.fabrig.ai** needs no step: fabrig's `.temper/` holds no
  `ways.toml`.
- **`[defaults] combine`** is format 1's too, read first by the build of
  `../draft/archive/temper-dir-settings.execution.md`'s S2; a build before it
  refuses it by name as a later build's, so a project landing it keeps
  its last good revision there. fabrig's `ways.toml` gains it only once
  dev.fabrig.ai runs a build that reads it
  (`../draft/archive/temper-dir-settings.md`, 8). No stored value moves: the
  train's combine is read from the revision's bytes, and a prepare
  request keeps its form (`../domain/landing-share.md`, 7).
- **The chat's members** (`[chat]`, `takes`) are format 1's too, changed
  in place (`../draft/one-door.md`, 7), read first by the build that
  reads them; a build before it refuses both as unknown keys, so a
  project landing one keeps its last good revision there. `producer =
  "handed"` and a change text's `handed` read as before.
- **Pair's members go:** `offers` and a way's `holds = ["copy"]` were
  read by one build alone, which offered the stock Pair; a project's
  revision holds them only where someone wrote that file by hand, since
  the gallery held it. Such a revision is refused
  by name at its next judgement; a stored revision holding one fails
  to resolve the way it touches until the project lands a fix, which is
  judged as any revision is. fabrig's `.temper/` holds neither.
- **Records:** old work keeps its recipes. No offer without a way is
  stored when the new build is deployed (`../draft/ways-only.md`, 9);
  a Pair record never supplies a way missing from a delivery or offer
  (`../domain/copies/offers.md`, 8).
- **`takes`' `words`, `documents` and `branch`** are format 1's too, read
  first by the build of C3 (`../draft/one-door.execution.md`); the build
  before refused each by name as a later build's, so a project landing
  one keeps its last good revision there. The stock Hand it over and
  Milestone take them from this build, in temper's own files, which no
  project's revision holds. fabrig's `.temper/` ways take `diff` alone.
  So is `diff` beside them, from `../draft/land-first.md`, 7's build.
- **`line` at most 160 bytes,** from 480, format 1's still: a file a
  project landed with a longer line keeps reading. A landing branch's
  tree is judged laid on itself (`temper-dir.md`, 8), so its revision
  is taken and the way resolves, its line cut (2); a change that writes
  the file is refused until its line fits, and one that leaves it lands.
  A line past 480 bytes, refused everywhere before, is held as any past
  160. No stored value moves: a revision keeps the file's bytes, and the
  cut is made at each read. The clients' wire carries a way's line,
  `OfferedWay`'s and `ChatExit`'s, at 160 bytes, a layout change, so a
  client of the build before finds temper's owner not served
  (`wires.md`, 9). The stock lines are 59, 80 and 71 bytes, fabrig's
  `.temper/` ways' the same, and the gallery's files carry no other.
- **`default`, one name,** in place of `[default]`'s table, is
  `temper-dir.md`, 10's; the stock's `change` and `goal` come with the
  same build (8), in temper's own files.
- **`takes` on a person's start,** valid before and format 1's still: a
  revision holding it is judged laid on itself, so it is taken and the
  way resolves with no `takes`, no longer an exit; an offer kept for it,
  whose accept was refused, is refused as a way no longer offered and
  offered again by none (`../domain/copies/offers.md`, 3.1). A change
  that writes the file is refused until it drops `takes` or starts
  otherwise. No stored value moves; the stock ways, the gallery's and
  fabrig's `.temper/` hold none.

## 12. Later

- **A role's name** beyond `owner`, with the pages' pass.
