# An agent named by its runs

Draft, 2026-12-12, from a chat with the user (task 40010). The user:
"right now agent runs for goal agents (designer and coordinator) are
being shown as 'goal' in the web UI. What would it take to have them
marked as 'designer' and 'coordinator' instead?", and chose names
carried with the charter, a project's charter taking the deployment's
where it names none, so that it works with the stock ways first and
fabrig's own `.temper/` then names them too. This draft covers how a
charter names its first runs and its later ones, so that the census,
its marks and every page that names a live agent call a goal's agent
"designer" until its first activation ends and "coordinator" after.

## 1. In one page

- **A charter's runs may have names** (3.1): two names, `first` and
  `later`, for the deployment's charters as a startup map keyed by
  charter name, and for a project's charter in its file. They are words
  alone: no run reads them, and no figure or grant moves.
- **An agent's kind name** (3.2) is the name the project's summary
  counts it under and its mark's key. Where its runs have names, it is
  `first`'s while the task's kept run reasons hold `first` (jig's
  `jig/docs/design/domain/tasks/messages.md`, 6), else `later`'s.
  Otherwise it is the binding name, as today.
- **The core resolves it** (3.3): the summary counts by it, and a live
  task's chip carries it, so every client shows the core's name. A
  client doesn't work it out itself.
- **temper's stock map names `goal`'s runs `designer` and
  `coordinator`** (4.1), and the stock marks get both names. A stock
  way's goal is then named so, with nothing else to change.
- **A project's charter file may name its own** (4.2) with a `runs`
  key. A project's charter that names none takes the map's entry for
  its name, so fabrig's goals are named so from the redeploy. Once
  dev.fabrig.ai reads the key, fabrig writes it in its `goal.md` (4.4).

## 2. Today

- **The goal's agent is one task under one charter:** charter 5,
  `goal`, its `designer` part on `first` and the sections of
  `coordinator` on the rest (`../domain/agent/charter.md`, 1). The
  designer is its first run and the coordinator each later wake; no
  record calls either by name.
- **Its name is the binding name:** the summary counts a running agent
  under its scope, the name of the project's charter it was bound by,
  else its charter's name, else "agent" (jig's
  `jig/docs/design/domain/engine/views.md`, 7). A client names a live
  agent by the same rule from its chip (jig's
  `jig/docs/design/client/domain/contract/documents.md`, 1), in
  `temper-client-domain-pages`'s `pages/tasks.rs`, `kind`.
- **So it is "goal" everywhere it's named:** a stock way's goal runs
  charter 5, unbound where its project holds no charter named `goal`
  (`../domain/ways/README.md`, 5; jig's
  `jig/docs/design/domain/tasks/recipes.md`, 6), named by the charter's
  name; fabrig's runs its `.temper/charters/goal.md`, bound by that name
  (`../domain/agent/project-charters.md`, 3). These all say "goal", and
  the terminal's Tasks list does too:
  - Home's Tasks tile (`../client/pages/home.md`, 1.1);
  - the Tasks page's Kind chips, each row's kind and a task's head
    (`../client/pages/tasks.md`, 2 and 3);
  - a piece page's Live now rows (`../client/pages/piece.md`, 2).
- **`first` is already kept:** an agent task's run reasons start as
  `first` (`jig-domain-tasks`'s `HostedRun::initial`) and are kept
  with the task. They are emptied when an activation ends
  (`jig-domain-tasks`'s `run.rs`): a park idle, a finish, or an end
  that holds the task. A retry and a run parked kept by its own question
  keep them (`messages.md`, 6). The core already chooses a task's
  `later` LLM choice by the same bit (jig's
  `jig/docs/design/client/domain/contract/documents.md`, 1).
- **Defaults are stored and compared:** a start compares each default
  it is given with the one the store holds, and a differing one makes
  a new settings revision (`jig-domain-core`'s `settings/restart.rs`).
  A name the binary gave a charter, but which the store and a client's
  whole `Charter` didn't carry, would look changed at every start and
  be lost by a person's edit. So the deployment's run names are
  startup data, as the kind marks are (3.1), not a charter's field.

## 3. In jig

### 3.1 Run names

- **What they are:** `RunNames { first, later }`, each a name as a
  charter's is (jig's `jig/docs/design/domain/engine/settings.md`, 1,
  *Names*), but never `job`, the summary's name for jobs (`views.md`,
  7). Neither must be unique: a run name may equal any other name, and
  agents named alike are counted together.
- **The deployment's: a startup map,** `agent_run_names` in the core's
  `Config`, beside `agent_kind_marks`: at most 256 entries, each a
  charter name and its `RunNames`, no name twice. The application
  gives it at each start; it isn't revisioned or stored, and no
  setting, overlay or person's change carries it, so a charter's
  settings, restore and edits are as today. A key is a name and may
  match no charter. A start whose map breaks a rule is refused, naming
  the entry, as a default out of shape is. jig's configuration document
  doesn't read one (9).
- **A project's charter's are its own:** `runs`, given with its set
  (jig's `jig/docs/design/domain/engine/project-charters.md`, 2), none
  or both names. A set whose charter's run names break the rules above
  is refused at its entrance as malformed, naming the charter (its 6).
  A composed charter has none.

### 3.2 The kind name

The kind name of an agent task, at the newest settings and its set:

1. **Its binding name B,** as today (`project-charters.md`, 4,
   *Following*): its scope's name where it is bound by name, else its
   charter M's name, else "agent".
2. **Its run names:** where it is bound by name, its project's
   charter's `runs` where that names them; else the startup map's entry
   for B; else none. So a project's charter named as a deployment's
   takes that charter's names, whatever its `settings`, unless it names
   its own, and a project's charter of another name keeps its own name.
   A composed charter's task, and an unbound one, take M's entry.
3. **The name:** with run names, `first` while the task's kept run
   reasons hold `first`, else `later`. Without them, B.

- **What moves it:** the `first` bit, which is the same bit that chooses
  the designer's part and the `later` LLM choice (2); a move of its
  scope or set by following (`project-charters.md`, 4); and a
  settings change renaming M, for an unbound task. The bit can leave
  while the task is held, not only at a park idle. So the name can
  move without a phase change, and each move marks the task's chip
  and its summary (3.3).
- **A goal's agent** is "designer" from its making through its first
  activation, retries and its continuations after a park kept by its
  own question included, and "coordinator" from that activation's end
  on.
- **The binding name stays:** following and a standing task's binding
  keep using B (`project-charters.md`, 4, *Following*). The kind name
  only changes what is shown and counted.

### 3.3 Where the core uses it

- **The summary** counts a running agent under its kind name and looks
  its mark up by it (`views.md`, 7; `settings.md`, 1, *Agent kind
  marks*); a job stays "job", mark 0. A task whose kind name moves
  while it is counted running marks its project's summary, as a phase
  move does (`views.md`, 7, *Marked by a move*); a settings rename
  already marks the summaries of the agents it renames.
- **The chip:** the owner's `ChipDetails` gains `kind`, a live agent
  task's kind name, filled where the core builds a task's chip. The
  engine's translation (`jig-protocol-engine-clients`'s
  `translate/chips.rs`) sends it as `ChipExecutorAgent`'s `kind`,
  `kind: option text 32 = none`, beside `charter` and `scope`. The
  client's link maps it into `ChipExecutor::Agent`'s `kind`
  (`jig-client-protocol-link`'s `client.maps`; `jig-client-domain`'s
  `contract/common.rs`). It is none for an ended task, whose kept
  summary no longer holds its reasons or scope. A move of the kind
  name changes the chip, so each watch holding its line is delivered
  the change, a move with no phase change among them.
- **A client names a live agent by `kind`**, and an agent without one
  by today's rule (`documents.md`, 1).

### 3.4 Kept and sent

- **The root's input:** `jig-domain-contract`'s `ProjectCharter` gains
  `runs: Option<RunNames>`, and the core's `Config` gains
  `agent_run_names` (3.1). `Charter` doesn't change.
- **Stored:** the settings family's `ProjectCharter` gains
  `runs: option RunNames = none`, marked `droppable`, with
  `record RunNames { first: bytes 32 later: bytes 32 }`. Droppable
  because run names only change what is shown: a build gone back
  drops them and names those agents as it always did, where keeping them
  would refuse its store's open (jig's
  `jig/docs/design/protocol/store/layouts.md`, 5.6).
- **Sent:** the chip's `kind` (3.3). `me`'s charters, the settings
  documents and a change's `Charter` don't change.
- **Bounded:** the map by its 256 entries of three names of at most 32
  bytes; a set's charter by two such names more, within the set's
  bounds (`project-charters.md`, 6); a chip by one such name more,
  priced where its `scope` is. None of them counts toward a charter's
  room, since no run reads them.

## 4. In temper

### 4.1 The stock

- **The stock run names** (`temper-engine-service-stock`, beside
  `agent_kind_marks`): one entry, `goal`, `first` `designer` and
  `later` `coordinator`, since charter 5's parts make a designer on
  `first` (`../domain/agent/charter.md`, 1). The root gives it as the
  core's `agent_run_names` at each start
  (`../protocol/configuration/engine.md`, 9). `temper.toml` doesn't set
  it (9).
- **The stock kind marks** (`../protocol/configuration/engine.md`, 9;
  `agent_kind_marks.json`) gain `designer` and `coordinator`, each 2,
  goal's mark (8). `goal` keeps 2, for a goal's agent of a project
  charter that names its runs otherwise, and for an ended one (3.3).
- **The stock ways** don't change: their goal's agent's binding name is
  `goal` whether it is bound or not (2), so the stock entry names it.

### 4.2 A project's charter file

- **`runs`**, a key of the front matter (`../protocol/temper-dir.md`,
  3.3): an inline table of two strings, each a name (its 4) other than
  `job`, `runs = { first = "designer", later = "coordinator" }`. When
  it is absent, the charter names none, and 3.2 gives it the stock
  map's entry for its name.
- **Its faults,** each at the key's line, after `format`'s and
  `settings`' own:
  - a value that isn't an inline table of strings, a `[runs]` table
    among them, or a missing or another key:
    ``.temper/charters/goal.md:2: `runs`: an inline table of two names,
    `first` and `later` ``;
  - a string that isn't a name: ``.temper/charters/goal.md:2:
    `runs.first`: `Designer` is no name: 1 to 32 lowercase letters,
    digits and `-`, from a letter``;
  - `job`: ``.temper/charters/goal.md:2: `runs.later`: `job` names
    jobs``.
- **Words alone,** as `line` is: no run reads it, so it changes no
  charter's room (`../protocol/temper-dir.md`, 8.1). An overlay's file
  naming it is refused at apply, ``…: `runs` is a project's charter
  file's key``, as one naming `settings` or `line` is. `temper ctl
  charter copy` writes none (5).
- **The code:** `temper-charter-set`'s `CharterFile` gains `runs`, read
  in `charter.rs` with the front matter's other keys; its overlay
  reader (`format.rs`) refuses it with the project's other keys. The
  root gives each charter's run names with the project's set
  (`../domain/agent/project-charters.md`, 4). A composed charter's
  files' `runs` are not read into it (3.1).

### 4.3 Clients

- **`kind`** (`temper-client-domain-pages`, `pages/tasks.rs`) takes the
  chip's `kind`, and today's rule where there is none.
- **Pages:** everything that draws `kind` shows the kind name, so these
  say "designer" and "coordinator", with no page's own change:
  - Home's Tasks tile names, from the summary
    (`../client/pages/home.md`, 1.1);
  - the Tasks page's Kind chips, each row's kind and a task's head
    (`../client/pages/tasks.md`, 2 and 3);
  - a piece page's Live now rows, a milestone's goals among them
    (`../client/pages/piece.md`, 2);
  - the terminal's same list.
- **Marks as today:** a row's dot takes its kind's mark from the
  running summary, neutral for a kind none of the running has
  (`../client/pages/tasks.md`, 2).
- **What stays:** a goal's or a milestone's own name, its template's
  shown name, a piece's recipe tags in Parts and the ways' headlines.

### 4.4 fabrig's `.temper/`

- **Once dev.fabrig.ai runs a build that reads `runs`:** fabrig's
  `.temper/charters/goal.md` opens with a front matter of
  `runs = { first = "designer", later = "coordinator" }`, in a landing
  of its own. Before then, the build there would refuse the key and
  keep the last good revision (`../protocol/temper-dir.md`, 10). Its
  goals are already named so meanwhile, from the stock entry (3.2).

## 5. Upgrades

- **No version moves:** fields added with their defaults in the
  settings family and the client wire
  (`skein/docs/design/data/codec/README.md`, 3). A stored set from
  before reads with none, so fabrig's set at dev.fabrig.ai takes the
  stock entry at the first start.
- **The client wire's layout moves,** so a client of another build is
  refused at its hello until it reloads or is updated (jig's
  `jig/docs/design/protocol/client/versions.md`, 1): a browser reloads
  to this build's bundle, and a terminal of the build before is
  refused until updated. A client of this build reads `kind` from every
  engine it is let to talk to, and keeps today's rule for a chip
  without one (3.3).
- **`runs` in a charter file** joins format 1 as `line` did: a build
  before refuses it, so nothing temper ships or writes names it, and
  fabrig doesn't write it, until dev.fabrig.ai runs this build (4.4).
  A build gone back then drops the stored names (3.4), and its last
  good revision of `.temper/` is the one before the key.
- **A deployment's own marks:** a present `engine.agent_kind_marks`
  replaces the stock map whole (`../protocol/configuration/engine.md`,
  9). Without the new names, it gives `designer` 1 and `coordinator` 2
  by jig's hash. Whether dev.fabrig.ai's configuration has one isn't
  known from here; if it does, its owner adds them.
- **An address picking `kind=goal`** keeps its pick as a zero chip that
  can be unpicked (`../client/pages/tasks.md`, 2).

## 6. Testing

Each in its crate's focused suite, as `AGENTS.md`, section 5 says:

- **The kind name** (`jig-domain-core`), with a startup entry for a
  charter's name:
  - its running task counts under `first`'s, then under `later`'s once
    its activation ended and a new wake runs it;
  - a retry, and a continuation after a park kept by its own question,
    stay `first`'s;
  - an activation ending into a hold moves the name with no phase
    change, and the chip's watch is delivered the move.
  - Binding cases:
    - a project's charter of the entry's name with no `runs` takes the
      entry, whatever its `settings`;
    - one with its own `runs` uses them;
    - one of another name keeps its name;
    - a composed charter's task takes M's entry;
    - a standing task moved by following takes its new set's names.
  - Each mark is looked up by the kind name; a job stays "job" and 0.
- **The map and the set** (`jig-domain-core`): a start whose map holds
  a malformed name, `job` as a run name, or a key twice is refused,
  naming the entry; a set with such a charter is refused at its
  entrance; a second identical start makes no settings revision.
- **The chip** (`jig-protocol-engine-clients`, `jig-client-protocol-link`):
  `kind` is translated both ways, and is none for an ended task.
- **Layouts:** the settings family's and the client wire's drift tests;
  a stored set without `runs` reading none; a later store's set with
  `runs` kept by the build before as dropped.
- **The file** (`temper-charter-set`, `temper-protocol-temper-dir`):
  `runs` reads; each fault of 4.2 with its words and line; a file
  naming both a bad `settings` and `runs` still gives `settings`'
  fault; an overlay naming `runs` refused; format 1's frozen fixtures
  still read (`../protocol/temper-dir.md`, 7).
- **The stock** (`temper-engine-service-stock`,
  `temper-engine-service-startup`): the stock entry, given at start;
  the startup marks test (`tests/agent_kind_marks.rs`) asserting all
  eight, `goal` still 2.
- **Clients** (`temper-client-domain-pages`, `temper-client-view`,
  `temper-client-view-work`): `kind` prefers the chip's and keeps
  today's rule without one. Home's tile and the Tasks page show
  "designer" and "coordinator" with mark 2 from a running summary. A
  milestone's Live now row shows a goal's agent as "designer". A
  journey whose walk shows a goal's agent is reprinted by the
  journeys' writer; a change edits no page (`AGENTS.md`, section 4).

## 7. What it changes elsewhere

- jig's `jig/docs/design/domain/engine/settings.md`, 1: run names as
  startup settings beside the kind marks, and the marks keyed by kind
  names.
- jig's `jig/docs/design/domain/engine/views.md`, 7: a running agent
  counted under its kind name (3.2), and a kind name's move marking.
- jig's `jig/docs/design/domain/engine/project-charters.md`, 2, 6 and
  8: a set's charter carries its run names, checked and stored.
- jig's `jig/docs/design/client/domain/contract/documents.md`, 1: the
  chip's `kind`, and a client names a live agent by it.
- `../domain/agent/project-charters.md`, 4: the root gives each
  charter's run names.
- `../protocol/temper-dir.md`, 3.3 and 10: `runs`, and its upgrade.
- `../protocol/configuration/engine.md`, 9, and the help's
  configuration reference
  (`temper/crates/temper-docs/help/reference/configuration.md`): the
  stock run names, and the stock marks keyed by kind names, not
  charter names.
- `../client/pages/home.md`, 1.1, `../client/pages/tasks.md`, 2, and
  `../client/pages/piece.md`, 2: the kind is the chip's kind name.

## 8. Open questions

- **The new names' marks.** Recommended: both 2, goal's mark, since
  they are one agent and the colour then still says "a goal's agent"
  while the words tell its run. Otherwise, a mark each, which with
  only five shares one with another kind's colour.

## 9. Later

- **A deployment setting its own run names:** an `[agent_run_names]`
  table in `temper.toml` and in jig's engine configuration document,
  as `agent_kind_marks` has.
- **A composed charter's run names,** named by its recipe's `agent`
  table.
- **A project's set's reads** (`project-charters.md`, 7) showing run
  names.
- **An ended agent's kind name,** kept with its record, so that its page
  names its last run.
- **Considered and not chosen:**
  - run names as a field of the deployment's `Charter` setting: it
    would need the store, a change's `Charter`, the settings form and
    restore to carry it (2);
  - a name for each part, since parts overlap and fabrig's
    coordinator sections hold `first` too;
  - two tasks, a designer and a coordinator, which would remake the
    goal;
  - a client rule for `goal`, since names in code are not a rule
    (`../protocol/configuration/engine.md`, 9).
