# A way's file, and `ways.toml`'s defaults

Provisional, 2026-11-28, from `../draft/ways-recipes.md`, sections 1 to
4, `../draft/ways.md`, 5.3, and `../draft/ways-temper-dir.md`, sections
1 to 3 (`../draft/ways.execution.md`, W4), revised 2026-11-29 for a
role's grant (`../draft/ways.md`, 7.3; W5). What a way's file
`.temper/ways/NAME.toml` says, what `ways.toml` adds for the project's
defaults across its ways, the stock ways' own files, the checks they
add to the judgement of `.temper/` (`temper-dir.md`, 8), and the lines
of a standing role's grant. How a way
is resolved and run is `../domain/ways/README.md`.

## 1. In one page

- **A way's file** (2) is a heading, a `start` and at most 8 task
  recipes, `[tasks.NAME]`, with an optional `[reaches]` table (5).
- **A recipe** (3) says its executor and, by what that executor is, its
  contract, holdings, edges, wakes and figures, and for a change or a
  branch, how it lands (4).
- **`ways.toml`'s defaults** (6): `[defaults]`, what every way takes
  where it says none, and `[tasks]`, the gate recipes the defaults name.
- **Read by one reader** (7): the judgement, the forge's revision and
  the engine's resolution read the same text to the same values; a key a
  later design adds is refused by name until the build that reads it.
- **The stock ways** (8) are files in temper's build, Hand it over and
  Milestone, read by the same reader.
- **The judgement's checks** (9), in a fixed order, each `FILE:LINE:
  why`.

## 2. A way's file

TOML read by `skein-toml` (`skein/docs/design/data/toml.md`), within
`temper-dir.md`, 3.2's bytes, its keys at format 1:

| Key | Its value | Absent |
|---|---|---|
| `format` | `temper-dir.md`, 7 | 1 |
| `headline` | UTF-8, 1 to 120 bytes, no control character | a fault |
| `line` | UTF-8, 1 to 480 bytes, no control character | none |
| `start` | the name of one of its `tasks` | a fault |
| `tasks` | a table of 1 to 8 recipes, each key a name (`temper-dir.md`, 4) | a fault |
| `reaches` | a classes table (5) | the defaults' (6) |

- **The way's name** is its file's stem; its tasks' names are its own
  (`../draft/ways.md`, section 9), and name nothing outside it.
- **An unknown key is a fault,** at any depth, as in `ways.toml`
  (`temper-dir.md`, 3.1); so is a value of another type, naming the key
  and what it must be.

## 3. A task's recipe

`[tasks.NAME]`. Its `executor` says what it is, and what else it may
hold:

| Member | For | Its value | Absent |
|---|---|---|---|
| `executor` | every recipe | `"change"`, `"gathering"`, `"person"`, or a table for an agent (3.1) | a fault |
| `contract` | an agent, a person | `"report"`, `"verdict"` or `"change"`; a person's not `"change"` | an agent's `"report"`, a person's `"verdict"` |
| `labels` | a person's verdict | 1 to 8 names, none twice | `["approve", "request-changes"]` |
| `holds` | an agent | `["branch"]` or `[]` | `[]` |
| `conversation` | an agent | a boolean | `false` |
| `delegates` | an agent | a table: each key a recipe of the way, its value `{ at_most = N }` or `{}`, N a whole number to 4,294,967,295 | none |
| `wakes` | an agent | an array of `results`, `questions`, `news`, `words` and `timers`, none twice | the charter's wake policy |
| `budget` | every recipe | an amount in the deployment's unit, as a start's `--budget` takes it (`../client/ctl/areas-goals.md`) | the layers' (`../domain/ways/README.md`, 3) |
| `deadline` | every recipe | whole seconds from its start, 60 to 31,536,000 | the layers' |
| `priority` | every recipe | a whole number, 0 to 4,294,967,295 | the layers' |
| `tracked` | an agent, a person | a boolean | derived (3.2) |
| `lands`, `into`, `landing`, `gates` | an agent holding a branch | 4.2 | 4.2 |
| `gathers` | a gathering | a recipe of the way | a fault |
| `into`, `producer`, `gates`, `landing`, `questions` | a change | 4.1 | 4.1 |

A member a row gives to another executor than the recipe's is a fault
naming both: ``.temper/ways/fast.toml:9: `gathers`: only a gathering
gathers; `build` is an agent``.

### 3.1 An agent's executor

| Key | Its value | Absent |
|---|---|---|
| `agent` | a charter's name; or a table `{ instructions = [FILE, ...], parts = [{ on = [REASON, ...], file = FILE }, ...] }` composing one charter in place | a fault |
| `settings` | the name of the deployment's charter whose settings it runs by | the named charter's own `settings`; for a composed one, its first file's |

- **A charter's name** is a project's charter file `.temper/charters/NAME.md`
  in a project's way, or the deployment's charter of that name in a
  stock way (8).
- **Composed in place:** `instructions` names 1 to 8 charter files,
  their instructions joined in order; `parts` names 0 to 16, each the
  file's instructions as one part, selected by `on`, reasons named as
  jig names them (`jig/docs/design/domain/tasks/messages.md`, 6). Each
  FILE is a project's charter file, by its name. The charter it makes is
  `../domain/ways/README.md`, 5's.
- **Later keys:** `model`, `effort`, `speed`, `sub_agents` and `later`
  are W6's (`../draft/ways.execution.md`), refused until then:
  ``.temper/ways/hotfix.toml:7: `model`: this temper-engine reads no
  model in a way; the charter's settings choose``.

### 3.2 Derived, and agreeing with itself

- **Derived:** an agent holding a branch is tracked and ended by its
  closer (`../domain/forge/branches-closer.md`, 1); an agent in a
  conversation is listed and ended by its requester; any other agent or
  person is ended by its result; a gathering is ended by its requester.
  `tracked` left out is `true` for an agent holding a branch and
  `false` for any other; `tracked = false` on one holding a branch is a
  fault.
- **Refused as contradicting** (`../draft/ways-recipes.md`, 2): `lands`
  without `holds = ["branch"]`; a conversation holding a branch; `gathers`
  anywhere but a gathering; a change's `producer` naming a recipe that
  isn't an agent with `contract = "change"`; a `gates` entry naming one
  that isn't an agent with `contract = "verdict"`, or one with `labels`;
  a recipe with `contract = "change"` that no change names as its
  producer; `delegates` or `gathers` naming a recipe not in the file, or
  a change's producer or gate; a change with `into = "parent"` started by
  a recipe that holds no branch.
- **Pair's and later goals' members,** refused by name until the build
  that reads them: `holds = ["copy"]`, `offers` and `producer = "handed"`
  ([`../draft/pair.md`](../draft/pair.md)); `lens`, `advisory`,
  `freshness` (W8); `share` (W12); `catch_up`, and `holds` on a
  gathering (W13).

### 3.3 The guardrails

`../draft/ways-recipes.md`, 1, as the reader checks them:

- **At most 8 recipes,** and **a tree at most 4 deep:** from `start`, the
  first level, along `delegates` and `gathers` alone; a change's
  producer and gates are its procedure's, no level (`../draft/ways-recipes.md`,
  2). A cycle is deeper than 4.
- **Executors, contracts, holdings and procedures are temper's:** the
  table of 3 and no other.
- **A gate is an agent with a verdict; an approval is a person's on the
  forge** (4.3): no agent's recipe meets one.
- **Words in charters, figures in settings:** a recipe names a charter
  and its settings charter, never their words or a model (3.1).

## 4. Changes, branches and landing

### 4.1 A change

`executor = "change"`, temper's change procedure:

| Member | Its value | Absent |
|---|---|---|
| `into` | `"parent"`, the branch its starter holds; `"base"`, the repository's landing branch | `"base"` |
| `producer` | an agent recipe with `contract = "change"` | a fault |
| `gates` | an array of agent recipes with `contract = "verdict"`, none twice; `[]` none | the defaults' for its `into` (6) |
| `landing` | 4.3 | the defaults' for its `into` |
| `questions` | `"up"` or `"none"`, how its producer's questions travel | the defaults' |

### 4.2 A branch

An agent with `holds = ["branch"]` lands its branch whole by temper's
closer (`../domain/forge/branches-closer.md`):

| Member | Its value | Absent |
|---|---|---|
| `lands` | `"whole"` | `"whole"` |
| `into` | `"parent"` or `"base"`, as a change's | `"base"` |
| `gates`, `landing` | as a change's, for the branch's landing | the defaults' for its `into` |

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

## 5. `[reaches]`

What reaches the work's requester, written out
(`../domain/forge/attention.md`, 6):

- **Its kinds:** `wording`, `retry`, `implementation`, `tests`,
  `dependency`, `departure` and `findings`, each `"decide"`, `"ask"` or
  `"ask-away"`.
- **`[[reaches.narrow]]`:** each `{ kind, words, class }`, words UTF-8 of
  1 to 120 bytes, no control character, as a classes table's worded
  item; within kind 8's bound of items (`configuration/settings-kinds.md`,
  1).
- **Present, it is whole:** a kind it leaves out is `"ask-away"`, so a
  table present and empty asks everything, even when away. Absent, the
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
  - `[[defaults.sets]]`, at most 6, each `{ name, patterns }`, a name
    (`temper-dir.md`, 4), unique, and 1 to 6 patterns of at most 80
    bytes, as kind 8's path sets' patterns;
  - `[[defaults.rules]]`, at most 8, each `{ sets, ci, up_to_date,
    gates, approvals }`: `sets` 1 to 6 names of `[[defaults.sets]]`, and
    at least one of the rest, as 4.3 and `gates` as above. A rule adds
    what it says to every change touching one of its sets.
    `unless_only` is W8's, refused until then.
- **`[tasks]`**, at most 8 gate recipes, each an agent with `contract =
  "verdict"` and no other member (3), its `agent` a charter's name and
  never composed in place, named as a way's tasks are. Only `[defaults]`
  names them.
- **The stock's defaults,** where `ways.toml` says none, or where the
  repository has none: `landing.base` CI and up to date, `landing.held`
  neither, no approval; `gates.base` the stock review, a recipe
  `{ executor = { agent = "reviewer" }, contract = "verdict" }` named
  `review`, `gates.held` none; Agents review's classes
  (`../domain/forge/attention.md`, 6); `questions = "up"`; no sets and
  no rules (`../draft/ways.md`, 5.3).

## 7. One reader

- **The values:** the reader gives a way's file as its recipes, each
  member as written or left out, and `ways.toml` as its offer, its
  defaults per command and its `[defaults]` and `[tasks]`. Leaving out
  stays leaving out: the layers fill it (`../domain/ways/README.md`, 3).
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
  narrow items run to kind 8's bound of items, 20, not a way's 13: a
  work whose classes are kind 8's takes its narrow items whole, and the
  seven kinds' rows sit beside them. The table is the work's alone,
  never sent or stored as a project's classes.
- **A change text,** what a change of the work, or a branch's landing,
  takes from its recipe: TOML holding
  - `into`, as 4.1, and `questions`;
  - `[producer]`, a change's alone, `{ charter, scope }` as a gate's
    below, its producer recipe's charter;
  - `landing`, as 4.3, `ci`, `up_to_date` and `approvals` each written;
  - `[[gates]]`, each `{ from, name, charter, scope, path_only }`:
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
  - `[[rules]]`, each a default rule with its sets' patterns written in:
    `{ patterns, ci, up_to_date, approvals, gates }`, its `gates` the
    names of `[[gates]]` entries from `"defaults"`.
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

## 8. The stock ways

- **Files in temper's build,** `hand-it-over.toml` and `milestone.toml`,
  the compositions of `../draft/ways-recipes.md`, 4, each with a
  `headline` and a `line`, and their `[reaches]` written out:
  `wording`, `retry` and `tests` at `"decide"`, the rest at `"ask"`, and
  a narrow item of `findings` at `"decide"`, "a repair goal for a
  routine red after landing". Hand it over's change takes `gates =
  ["review"]` and its own `review` recipe; Milestone's goal lands
  `into = "base"` with `gates = []`, as Draft first's landing; its
  change lands `into = "parent"`.
- **Pair** joins them when [`../draft/pair.md`](../draft/pair.md) lands.
- **Their charters are the deployment's,** by name (3.1): `implementer`,
  `reviewer` and `goal`.
- **Judged in the build's tests,** against the stock's charters, with no
  fault; `way copy` writes them (`../client/ctl/ways.md`).

## 9. What the judgement adds

In `temper-dir.md`, 8's order, a file's lines in order:

- **`ways.toml`:** `[defaults]`' and `[tasks]`' keys and values (6), then
  each `[default]` way fitting its command: `chat` a way starting with
  an agent in a conversation, `change` a change, `goal` an agent in no
  conversation, `milestone` a gathering, ``.temper/ways.toml:6:
  `default.goal` names `hand-it-over`, which starts with a change``.
- **Each way's file:** its keys (2), each recipe's members (3, 4), the
  recipes agreeing (3.2), the guardrails (3.3), then its charters: each
  charter a recipe names, and each composed file, a charter file of the
  tree, ``.temper/ways/milestone.toml:22: `careful-implementer` has no
  file: .temper/charters/careful-implementer.md``, since a project's way
  never runs the stock's words (`../draft/ways-charters.md`, 1); and
  each `settings` a charter the deployment offers, as a charter file's
  is (`temper-dir.md`, 8).

## 10. Testing

Focused, with fuzzy where it says, in the reader's crate.

- **Every fault** of 2 to 9: a table of files, one per fault, its words
  and line.
- **Every member** of 3 and 4 read as written and left out, and the
  derived flags of 3.2.
- **The stock ways** read and judge with no fault against the stock's
  charters, and Hand it over's and Milestone's recipes are 8's.
- **The fixtures:** `../../examples/formats/ways/1/` reads with no
  fault; `temper-dir/1/`, written before a way's members were read,
  reads with the faults this reader names for it, its words pinned
  (`temper-dir.md`, 7).
- **Fuzzy:** any way's file within the bounds is judged within them and
  the same twice; a good file with one member changed to a fault's form
  is judged with that fault.
- **A role's grant** (7.2): each fault, its words and line; the lines
  found among other words; fuzzy, any grant within the bounds written
  and read back to the same values.

## 11. Upgrades

- **No format moves:** every key here is format 1's, read first by this
  build. A build before it refuses `[defaults]` and `[tasks]` in
  `ways.toml` as unknown keys (`temper-dir.md`, 3.1), so the last good
  revision holds there; it judged nothing of a way's file but its
  `format`, and no project's work read one.
- **dev.fabrig.ai** needs no step: fabrig's `.temper/` holds no
  `ways.toml`.

## 12. Later

- **Models in a way** (W6), **gates' lenses and several approvals with
  `unless_only`** (W8), **`share`** (W12), **a gathering's branch and
  `catch_up`** (W13), and **Pair's members** when its draft lands.
- **A role's name** beyond `owner`, with the pages' pass.
