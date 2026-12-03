# Ways only: every start is a declared way

Draft, 2026-12-03, from a chat with the user that day. The user: "What I'd like the end state to be is to remove anything 'legacy' and 'hard-coded' regarding the way a piece of work is executed. Ideally any piece of work that gets started in temper by any eligible party […] should come from a declared 'way'. A declared way is either defined in the stock ways (if the project has no .temper/ways in its home repo) or in .temper/ways. The ways should be flexible and generic, and use their own terminology if desired. 'goal' 'milestone' 'hand-it-over' is the stock terminology […]. Internally temper should have no hard-coded terminology or assumption associated with ways, and the UI neither (ctl, web, TUI) since those details are dynamically defined by ways." It asked, too, where Work's Drafts fit. What started it: fabrig's ways had just been changed so that its triager could start goals, and the triager started change 31820 instead; its `change` tool takes `change start`'s default way, the first offered way whose start is a change (section 2.2).

It takes up [ways.md](ways.md), section 4 (a piece of work's way) and section 12's picking of a way, and [one-door.md](one-door.md), section 1's "Direct starts stay": they stay, through one start. It revises [ways.md](ways.md), [one-door.md](one-door.md), [surfaces.md](surfaces.md) (sections 5 and 12, Work's Drafts), [after-landing-repairs.md](after-landing-repairs.md) (section 8, repair goals) and [follows.md](follows.md) (a follow's producer) as section 7 says, and wins where they differ until its plans fold it in. It takes from [one-door.execution.md](one-door.execution.md), C5.2 and C6, the retirement of the old doors, leaving their drawing to the user. The same day the user settled: no support for work already running of no way ("No work is currently scheduled without a way, and I'll make sure no one will"); the web's and the TUI's old doors go now, since both start work through ways already ("no need to hold back"), with reasonable decisions where a page needs a tweak and the playground's examples ported cheaply ("I'll revise it separately"; "Once everything works and I can be confident ways are the only door left to start work, I'll revise the UX accordingly"); the stock gains a standalone goal; `ways.toml` stays at format 1; and the stock ways are named for what each makes, Hand it over becoming `change`, while "change" and "branch" stay temper's words for its forge mechanism.

## 1. In one page

- **Every piece of work starts in a declared way** (section 3): one of the project's ways, from its `.temper/`, or the stock's where it has none. No party, person, service, standing role, chat or code acting on a setting, makes work of no way, and no code runs one.
- **The stock ways are `land`, `change`, `goal` and `milestone`** (3.2), each named for what it makes: Hand it over becomes `change`, and the stock gains `goal`, one agent building on its own branch, landing whole, as fabrig's own `goal` way.
- **One start** (section 4): a way, and what the way's start takes: words, documents, a repository, the work it joins, its values and what it waits for. The way's `start` recipe says what is made. No start names a kind of work, and none is fitted to one.
- **One default** (4.2): `ways.toml`'s `default`, a way's name, in place of `[default]`'s table keyed by `change`, `goal` and `milestone`.
- **One tool for agents** (section 5): a standing role starts a way its grant names, and running work starts a recipe its recipe `delegates`, each with `start`, in place of `goal` and `change`. A role's brief lists the ways its grant names, each by its headline and line, as a chat's brief lists its exits, so a role chooses by the ways' own words.
- **Code acting on a setting starts a way too** (5.5): a repair names a way, as a follow does for its changes, in place of their settings' own shapes.
- **No built-in kinds** (section 6): no `Command` in the engine or on the wires; a piece of work carries its way's name, headline and recipes, and what a person reads of it comes from them. The executors a way's file names, an agent, a change, a gathering and a person, stay: they are what ways are built from, not what they are called.
- **What retires** (section 7): `goal start`, `change start` and `milestone new` for `work start`; `--template` on a start of work; the engine's paths that make or run a goal or a change of no way; the settings' three stock presets and kind 7's `way`; the web's and the TUI's old doors: the chats of the old kinds, the design session, `/draft`, the start sheet, and landed drafts with Work's Drafts. The playground's script and the tiers' chat stories offer a way instead.
- **What stays** (section 8): the way's file and its resolution, a chat and its offers, the floor, standing roles and Ask temper, each started at its own door, and jig's templates as the shapes recipes resolve to.

## 2. Today

### 2.1 Who starts work

- **A person,** with `temper ctl`, the web or the TUI.
- **A service,** jig's other party: "A party is a person or a service", a service "makes the requests a person makes" (`jig/docs/design/domain/people/README.md`, 3). An agent outside the deployment acts either as its person, through their sign-in, or as a service.
- **A standing role,** which is no party but a task of its person's, starting work with its `goal` and `change` tools under its grant (`../domain/ways/README.md`, 10; `../domain/agent/standing.md`, 5).
- **A chat,** by an offer its person accepts (`../domain/copies/offers.md`, 3); and the chats today's web pages start, of charter 1, by their own `goal` and `change` (`../domain/agent/tools-goal.md`, 1; `../domain/agent/tools-change.md`, 1).
- **Running work,** along its way's edges: a goal's coordinator calls `change` or `goal` naming a recipe its recipe `delegates` (`../domain/agent/tools-change.md`, 1, `recipe`; `jig/docs/design/domain/tasks/recipes.md`, 4).
- **Code on a setting's behalf:** a repair goal for red findings, made by the root for the triager in the shape kind 4's `repairs.goal` gives (`../domain/red-repairs.md`, 4.3 and 7); a follow's changes, made by the follow task with kind 12's `producer` (`../domain/forge/follows.md`, 2 and 4).

### 2.2 A way chosen by a built-in name

- **Four commands are built in:** `chat`, `change`, `goal` and `milestone` (`Command`, `temper/crates/temper-protocol-ways/src/way_types.rs`). A way fits one by the shape of its `start` recipe: a change for `change start`, an agent in no conversation for `goal start`, a gathering for `milestone new` (`../domain/ways/README.md`, 2; `fits` in `temper/crates/temper-engine-domain-ways/src/work/offers.rs`).
- **`ways.toml`'s `[default]`** is keyed by those commands (`../protocol/temper-dir.md`, 3.1): fabrig's says `goal = "goal"`. A command it names no way for takes the first offered way that fits; the stock's default for `change` is the literal `hand-it-over` (`default` in the same file).
- **The wire carries the command:** `StartWork { project, command, way, … }` (`../client/ctl/ways.md`, 4).
- **A role picks a tool, then the tool picks the way.** `goal`'s declaration says "For a change to a repository, call change" (`../domain/agent/tools-goal.md`, 1). A role that calls `change` naming no way, in fabrig, whose `[default]` names none for `change`, gets the first offered way whose start is a change: Hand it over. Work so started has a way, but no role chose it by the ways' own words.
- **A way's agent start is labelled a goal** and a gathering a milestone: resolution takes the shapes of templates 2 and 8 (`../domain/ways/README.md`, 4), and Work finds goals and milestones by those labels (`../client/pages/work.md`, 1), whatever the way calls them.

### 2.3 Work of no way

- **A start with `--template`,** from any command, runs with no way (`../domain/ways/README.md`, 2). So does `goal start` or `milestone new` in a project with no `ways.toml`, and a role's call there (`../domain/ways/README.md`, 10).
- **The web and the TUI** start from templates, with no way: the web's New, its chats of the old kinds and its start sheet; the TUI's design session (`../client/pages/goal.md`, 3; [one-door.status.md](one-door.status.md)).
- **The engine makes them:** a goal from template 2 and the caller's charter where the caller's work has no recipes (`member` in `temper/crates/temper-engine-domain/src/route/goal.rs`), a change from the procedure's own shape (`change_member`, called from `temper/crates/temper-engine-domain/src/route/forge_route/work_change.rs`).
- **Repairs and follows** take their shapes from settings (2.1), never a way.

### 2.4 Three things called a way

- **A way's file,** `.temper/ways/NAME.toml` or the stock's (`../protocol/way-file.md`, 2 and 8): what this draft keeps.
- **The settings' stock ways,** You approve, Agents review and Draft first (`../protocol/configuration/settings.md`, 8): presets of a project's rules, classes and kind 7, Draft first bringing a triager. The engine still names them in a refusal (`way_pages.rs` in `temper/crates/temper-engine-domain-reporting/src/`).
- **The start sheet's "How it runs":** a choice among the project's tracked templates, kind 7's `way` the default (`../client/pages/goal.md`, 3; `../protocol/configuration/settings-kinds.md`, 1).

### 2.5 Drafts

Work's Drafts lists two things, "a goal starts from each" (`../client/pages/work.md`, 1, *All*):

- **A draft being written:** a design session, a chat of template 6 and charter 12 whose draft is one document in the store, whose "Start goal…" copies it into a goal's words (`../client/pages/chat/document.md`, 1). [one-door.md](one-door.md), 3.3 replaces it: a chat writes its drafts in its own documents, or where the project's guide names a place, in the repository, and offers a milestone. Its retirement is one-door's C5.2 and C6, not scheduled ([one-door.execution.md](one-door.execution.md), 1).
- **A landed draft:** a file on a landing branch its writer said ready with `temper ctl draft` (`../domain/forge/drafts.md`, 1 and 2; `../client/ctl/areas.md`, 7), whose card opens the start sheet, its ways templates (2.4). No way takes part; a landed draft is a start's input marked by hand.

Under ways, a draft is no kind of work. It is what a way's start takes, `documents` from a chat's offer or words citing a path, so neither part has a place left.

## 3. The rule

### 3.1 What a start is

- **A start makes the root of a piece of work:** a task with no parent in the project's work, its recipes kept on it (`jig/docs/design/domain/tasks/recipes.md`, 3). Every such task is made by a start in a way, whoever asks: a person, a service, a standing role, an offer's accept, or code acting on a setting (5.5).
- **Inside a piece of work,** a task is made along its way's edges, from a recipe its recipe `delegates` or `gathers` (`jig/docs/design/domain/tasks/recipes.md`, 4), as today. That is no start; it is the way running.
- **Not work:** a chat (`[chat]`, `../protocol/way-file.md`, 6.1), Ask temper, a standing role, a trial and the status agent. They make no code change of their own, and each keeps its own door (section 8).

### 3.2 Every project has ways

- **Its own or the stock's,** as today (`../domain/ways/README.md`, 2): where the home's revision holds `ways.toml`, its `offer`; else the stock's; and a project with no home, the stock's. So "no way" is never a project's state, only a start's refusal.
- **The stock's ways are named for what each makes** (the user, 2026-12-03): `land`, your own diff; `change`, one change an agent writes and another reviews; `goal`, one goal building its changes on its own branch; and `milestone`, several goals; offered in that order (`../protocol/way-file.md`, 8). `change` is Hand it over renamed, its file otherwise as it is, its headline "Change" and its line "Describe a change. One agent writes it, another reviews it, and temper lands it." Fabrig's own `.temper/ways/hand-it-over.toml` becomes `change.toml`, its `offer` with it; the gallery's entry follows (`../protocol/way-gallery.md`); a role's grant naming `hand-it-over` is amended by its person or a maintainer before the build is deployed (`../domain/ways/README.md`, 10); and a chat's standing offer of `hand-it-over` is carried over to `change`, as code already offers again an offer whose way is no longer an exit (`../domain/copies/offers.md`, 3). `goal` is fabrig's `.temper/ways/goal.toml` with no models named, so its agents take their charters' (`../domain/ways/README.md`, 3): its start `goal`, an agent of the stock charter `goal` holding its own branch, landing whole into the repository's landing branch, CI and up to date, delegating changes into its branch, each built by the implementer, its `[reaches]` Milestone's. It takes `words` and `documents`, as Hand it over and Milestone do, so it is a chat's exit too, between them (`../protocol/way-file.md`, 4.4); fabrig's own `goal.toml` gains the same `takes`, so its chats offer it. So every project has a way for one goal: a person's, a role's, a chat's and a repair's (5.5). `goal`'s headline is "Goal" and its line fabrig's, "Build one goal on its own branch and land it when done."
- **Unread waits,** as today: a project with a home whose `.temper/` has not been read yet answers a start unread, and the terminal waits (`../domain/ways/README.md`, 2).

### 3.3 No work of no way

- **A start that names no way and finds no default is refused,** naming the ways offered: ``no default way in acme; it offers change, milestone``. Nothing falls back to a template.
- **No code for live work of no way:** none is live when the build that ships this lands (the user, 2026-12-03), so the engine keeps no path that makes, wakes, repairs or closes one. Work of no way that has ended stays on the record and reads with no way.

## 4. One start

### 4.1 The act

- **`StartWork { project, way, words, repository, into, values, after }`** on the clients' wire, and its keyed request in the engine: the `command` member goes (`../client/ctl/ways.md`, 4).
- **The way's `start` recipe says what is made,** as resolution does today (`../domain/ways/README.md`, 4): an agent, a change, a gathering, or a person. Nothing is fitted to a command.
- **Its inputs are refused where the start can't take them,** each named, in place of a command that doesn't fit: `repository` where the start holds no branch and makes no change; a `priority` where its start isn't tracked (`../domain/ways/README.md`, 2); `into` where the work named gathers no recipe. A landing exit is still refused, since only an accept starts one (`../protocol/way-file.md`, 4.4).
- **A start whose way begins with a gathering** is still a person's own: a role's proposes it (`../domain/ways/README.md`, 10).

### 4.2 The default

- **`default = NAME`** in `ways.toml`, a way `offer` names that isn't a landing exit. With none, the first such way `offer` names. The stock's default is `change`, its first way that isn't a landing exit.
- **A role's default** is the first way its grant names, never the project's (5.2).

### 4.3 Into running work

- **`into WORK`** adds a task to a piece of work whose start gathers: the task is made from the gathering's `gathers` recipe, as `goal start --milestone` makes a goal today (`../client/ctl/ways.md`, 1). `way` beside it is refused: the work's way decides.

### 4.4 In `temper ctl`

- **`work start --project PROJECT [--way NAME] [--into WORK] [--repository OWNER/NAME] (--budget AMOUNT | --as-allowed) [VALUES] TEXT`,** its values the flags `goal start` takes today (`../client/ctl/ways.md`, 1). `goal start`, `change start` and `milestone new` go, with no alias (section 7), since no path is kept that nothing needs (the user, 2026-12-03).
- **Its answer** prints the work's root, its way and source, its start recipe's name and what was ignored, as a start's does today.
- **`way list`** prints each way with what its start takes, so a script knows which flags apply (`../client/ctl/ways.md`, 2).

## 5. The parties

### 5.1 A person, or a service

- **`temper ctl work start`** (4.4).
- **The web and the TUI:** a chat in its own copy, started through `StartWork` as both start it today (`../client/tui/pages/copy.md`, 1), and its offers. Their old doors go (section 7), each page tweaked only as far as it must be to draw without them; the user then revises the pages as a whole (the user, 2026-12-03).
- **A service** starts as a person does, with its own identity and authority.

### 5.2 A standing role

- **`start`,** one tool, in place of `goal` and `change`: `way`, a way its grant names, or left out its default (4.2); `words`; `repository`; `into`; its values within its grant (`../protocol/way-file.md`, 7.2). The grant's refusals stay (`../domain/ways/README.md`, 10).
- **Its brief lists its ways:** each way its grant names and the project offers, by its name, headline and line, and what its start takes, as a chat's brief lists its exits ([one-door.md](one-door.md), 3.1). Its charter says to choose by those words; no tool declaration names a kind of work.
- **A role with no grant** starts the project's default way alone.
- **Its `delegate`** never makes a root of work: a leaf alone, as with `ways.toml` today (`../domain/ways/README.md`, 10).

### 5.3 Running work

- **`start` with `recipe`:** a recipe its own recipe `delegates`, the task made from it, whatever its executor, in place of `goal` and `change` naming one (`../domain/agent/tools-change.md`, 1; `../domain/agent/tools-goal.md`, 1). Members that only one executor takes, a change's `repository`, `after` and `questions`, an agent's `agree`, are refused on another, naming the recipe's executor.
- **Its brief lists the recipes it may start,** by their names in the way's file, so a way's own words for its tasks reach its agents.
- **An advisor stays a leaf,** of no recipe, as a sub-agent is: it changes nothing and starts nothing.

### 5.4 A chat

- **Its offers, unchanged** (`../domain/copies/offers.md`, 3): an accept is a start in the offer's way. The chats of the old kinds, and their `goal` and `change`, go with [one-door.md](one-door.md)'s C6.

### 5.5 Code acting on a setting

- **A repair** names a way: the triager's or a person's `repair` act (`../domain/red-repairs.md`, 4.1) starts the way its `way` names, or the triager's default (5.2), with the findings in its words, and routes them to the work's root. Kind 4's `repairs.goal` goes; its counts and deadline stay (`../domain/red-repairs.md`, 7).
- **A follow's changes** start a way whose start is a change: kind 12 names it in place of `producer` (`../domain/forge/follows.md`, 2), the follow task its requester as today.

## 6. No built-in kinds

### 6.1 In `.temper/`

- **`default`** (4.2) in place of `[default]`'s table (`../protocol/temper-dir.md`, 3.1), at format 1 still (section 9).
- **The executors stay** (`../protocol/way-file.md`, 3): `agent`, `change`, `gathering` and `person` are the parts ways are made of. A way's own words are its name, its `headline`, its `line` and its recipes' names.

### 6.2 In the engine

- **No `Command`:** a start takes a way, and resolution reads what its start is. The stock's literal default goes with the table (4.2).
- **Its words name ways and recipes:** a refusal says ``way `fix` starts with a change; `--into` needs a gathering``, never "goal" or "milestone" as a kind. The settings' three presets and their words go (section 7).
- **Labels stay jig's index,** given by a recipe's shape as today, so a list can find live work; no client shows a label as a word.

### 6.3 On the wires

- **A piece of work carries its way:** its root's row names the way, its source and revision, its headline, and its start recipe's name, and each task of it its recipe's name, so a client draws them from the way's own words. Ended work of no way carries none.
- **`StartWork` loses `command`** (4.1). A client of the build before still sends it; the engine ignores it and starts the default way, or the way named.

### 6.4 In the clients

- **Every word for a kind of work** comes from the way: "Start goal…", Work's Goals and Changes filters, Decided for you's "Start a repair goal" and their like are drawn from the way's headline and recipe names.
- **"Change" and "branch" stay temper's words** for what it does on a forge (the user, 2026-12-03): a change is one branch, its pull request, the agent writing it, its checks, review and repairs, its place in the queue and its landing, whatever the forge calls its pull request, so the Changes page and its landing line keep their words. "Pull request" names the forge's object alone, where a page links to it. The stock way `change` (3.2) makes one change, so the word means the same in both places.
- **The page design is the user's:** this draft removes the old doors (section 7) and gives the pages what to draw, by 6.3, each page tweaked only as far as it must be to draw without them; once ways are the only door, the user revises the pages as a whole (the user, 2026-12-03).

## 7. What retires

| What | Where it is | Retired by |
|---|---|---|
| `goal start`, `change start`, `milestone new` | `../client/ctl/areas-goals.md`, 1; `../client/ctl/milestones.md`, 2; `../client/ctl/ways.md`, 1 | `work start` (4.4) |
| `--template` on a start of work; template 4, `draft-goal` | `../client/ctl/areas-goals.md`, 1; `../protocol/configuration/stock-settings.md`, 1 | 3.3 |
| the engine's goal and change of no way, made or run | `route/goal.rs`'s `member`, `change_member` (2.3), and every path that wakes, repairs or closes work of no way | 3.3 |
| `[default]`'s table, `Command`, the fitting | `../protocol/temper-dir.md`, 3.1; `../domain/ways/README.md`, 2 | 4.2, 6.2 |
| a role's `goal` and `change`; a coordinator's | `../domain/agent/tools-goal.md`, 1; `../domain/agent/tools-change.md`, 1 | `start` (5.2, 5.3) |
| kind 4's `repairs.goal`; kind 12's `producer` | `../domain/red-repairs.md`, 7; `../domain/forge/follows.md`, 2 | 5.5 |
| You approve, Agents review, Draft first; kind 7's `way`, `goals` and `changes`; kind 10 | `../protocol/configuration/settings.md`, 8; `../protocol/configuration/settings-kinds.md`, 1 | the project's ways; [ways.execution.md](ways.execution.md), W14 |
| landed drafts: the rows, the subject `drafts`, `temper ctl draft`; kind 7's `drafts`; Work's Drafts | `../domain/forge/drafts.md`; `../client/ctl/areas.md`, 7; `../client/pages/work.md`, 1 | a way's `documents` or words (2.5); the user removes the existing ones (2026-12-03) |
| the design session: template 6, charter 12, its stored document, the web's `NewChat { draft }`, the TUI's `/draft` and its `/goal` | `../client/pages/chat/document.md`, 1; `../client/pages/chat/README.md`; `../client/tui/pages/design-session.md`, 1 | a chat in its own copy, its documents, and its exits (5.1) |
| the start sheet and every "Start goal…" | `../client/pages/goal.md`, 3 | a chat's exits (5.1) |
| the chats of the old kinds, template 1 as a door, charter 1, and their `goal` and `change` | `../domain/agent/agents.md`, its opening table; `../domain/agent/tools-goal.md`, 1 | a chat in its own copy (5.1) |
| the playground's scripted chat, a chat of template 1 whose script calls `delegate` with the change procedure | `../protocol/setup/playground.md`, 5 | a chat in its own copy whose script offers `change`, the person accepting it, and the scripted model's turns for the change's agents, its review's verdict among them: the least script that keeps the example landing, which the user revises later |
| the tiers' chat stories started with `chat start --template chat` | `../testing/live-tier.md`; `../testing/process-tier.md` | a chat in its own copy, an offer accepted where a story needs a delegate, as the terminal's stories already do ([one-door.execution.md](one-door.execution.md), C5.1) |

## 8. What doesn't change

- **A way's file, its resolution, its record,** and running work keeping its way (`../protocol/way-file.md`; `../domain/ways/README.md`, 4, 6 and 9).
- **The chat** and its offers, `[chat]`, `takes` and the accept (`../domain/copies/offers.md`).
- **The floor** and the work's own rule (`../domain/ways/README.md`, 3 and 7).
- **Standing roles** start with `role start`, and a way still brings none (`../domain/ways/README.md`, 10). **Ask temper** keeps its door.
- **jig's templates** stay the shapes recipes resolve to (`../domain/ways/README.md`, 4); only their use as a door goes.

## 9. Upgrades

- **No live work of no way** reaches the build that ships 3.3: the user sees to it, and removes the existing drafts (2026-12-03). The build carries no path for one; ended work of no way reads with no way (6.3).
- **A stored setting retired** (kind 4's `repairs.goal`, kind 7's members, kind 10, kind 12's `producer`) keeps its tombstone in its family's text, and a landed draft's rows and a design session's document are dropped by a store job of their own, until dev.fabrig.ai has passed the layout (`AGENTS.md`, 2).
- **`ways.toml`'s `[default]` table** is not read after `default` comes, and `format` stays 1, an upgrade in place (the user, 2026-12-03; `../protocol/temper-dir.md`, 7): fabrig's own `ways.toml` moves in the part that adds `default`, and a project of dev.fabrig.ai's with its own `[default]` is moved by the user before that build is deployed, so no reader keeps the old form.
- **A client of the build before** sends `command`, which the engine ignores (6.3); its `goal start` and the like are gone with its build.

## 10. The parts and how to check each

Each part lands whole, with its own tests from the focused and fuzzy suites; walks come after landing, on the user's word. Main stays redeployable to dev.fabrig.ai at each landing, and no part leaves a person without a way to start what they could before.

| Part | What it builds | How it is checked | Needs |
|---|---|---|---|
| O1, one start | `StartWork` without `command`; `default`; `into`; the inputs' refusals (4.1); the engine's refusal words (6.2); the stock `goal` (3.2) and fabrig's `goal.toml`'s `takes`; Hand it over renamed `change` in the stock, in fabrig's `.temper/` and in the gallery, a standing offer carried over; `work start` and `way list`'s takes in `temper ctl`; `goal start`, `change start` and `milestone new` gone; fabrig's `ways.toml` moved | world tests: a start in each stock way and in fabrig's own, with and without `--way`, `--into` a gathering, and each refusal by its words; the stock ways judged with no fault and a chat offered `goal` as an exit; `temper ctl` tests of `work start`'s parsing and answer; no `Command` left in `temper-protocol-ways` or `temper-engine-domain-ways` | none |
| O2, agents' `start` | `start` for roles and running work (5.2, 5.3); a role's brief listing its ways and a coordinator's its recipes; `goal` and `change` gone from roles and coordinators | world tests: a triager granted `goal` and `change` starting each by name, and its default; a coordinator starting a change recipe and an agent recipe, and refused one its recipe doesn't delegate; a brief's lines checked byte for byte | O1 |
| O3, code acting on a setting | a repair's way (5.5) and a follow's way; kind 4's `repairs.goal` and kind 12's `producer` retired, with tombstones | red-repairs' and follows' world tests, each starting its way, a repair in the stock `goal` on a project with no `.temper/`; a store upgrade test of the tombstoned members | O1 |
| O4, the wires carry ways | each work root's way, headline and recipe names on the clients' wire and in `task show` (6.3) | wire codec tests; `task show` tests | O1 |
| O5, the old doors go | from the web and the TUI: the chats of the old kinds, the design session, `/draft` and `/goal`, the start sheet and "Start goal…", landed drafts with Work's Drafts and `temper ctl draft`, each page tweaked only as far as it must be; the playground's script and the tiers' chat stories ported (section 7) | client and world tests of each page drawing without what went; the playground's check (`../protocol/setup/playground.md`, 11) passing with its port; the tiers' stories written and compiled, run after landing as `AGENTS.md`, 5 says | O1 |
| O6, no work of no way | the engine's paths for work of no way gone, made or run (3.3); `--template` refused on a start of work, `chat start --template` kept for Ask temper alone; templates 4 and 6 and charters 1 and 12 retired; the settings' presets, kind 7 and kind 10 retired, with tombstones and the store job (section 9) | world tests that no path makes a root of no way and that each start's refusal names the ways; store upgrade tests | O2, O3, O5 |

O1 to O4 are the engine's, the wires' and `temper ctl`'s; O5 takes the old doors out of the pages, which already start work through ways (5.1); O6 then removes what no client reaches any more.

## 11. Open questions

- **One default or one per party.** Recommended: one `default` for persons and services, and a role's the first way of its grant (4.2), with no per-party table, which would bring keyed defaults back.
