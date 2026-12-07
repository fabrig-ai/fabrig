# Areas and their owners

Provisional, 2026-11-11, from `../draft/standing-roles.md`, sections 4,
8 and 10. A project's work is cut into areas said in words, each with
an owner: a standing role (`agent/standing.md`), a person, or a role of
the project's people. What comes in, a finding (`findings.md`), reaches
the owner of its area, or the project's triager while it has none; the
triager reads it against the areas' words and hands it on, or keeps it.
Routing by path is later (`../draft/standing-roles.md`, section 13).
Revised 2026-11-30 from `../draft/archive/temper-dir-settings.md`, sections
3.3 and 4.2 (`../draft/archive/temper-dir-settings.execution.md`, S2): a home
holding `.temper/areas.toml` (`../protocol/areas-file.md`) gives the
project its areas' names and words, kind 14 their owners by name.

## 1. In one page

- **An area** (section 2): a name, what it covers in words, and its
  owner. Its name and words are the home's `.temper/areas.toml` where
  the home holds one, else kind 14's; its owner is kind 14's, by name.
- **The triager** (section 6) is a project's setting too, kind 15: the
  owner of what has no area.
- **An owner** (section 3) is a task, a party, a role of the project's
  people, or the standing role a charter runs in the project.
- **Every finding has exactly one owner** (section 4), derived, never
  stored: its area's owner, else the triager, else the project's
  owners, each where it stands.
- **Routing** (section 5): a finding filed with an area is its owner's
  at once, with no agent's run; one filed without is the triager's,
  which hands it to an area with why in a line, or keeps it.
- **An owner hears** a finding that becomes theirs: a task as news, a
  person in Needs you (section 5).
- **Acts** (section 7): anyone of the project files and reads; a
  finding's owner, or the project's owners, hands it on and triages it
  (`findings.md`, section 6).

## 2. An area

- **Its name:** 1 to 32 bytes of lowercase ASCII letters, digits and
  `-`, starting with a letter, unique in its project. A finding's label
  is `area:` and the name (`findings.md`, section 2).
- **Its words:** what it covers, 1 to 480 bytes of UTF-8 with no control
  character, read by the triager to judge where a finding goes and by
  the area's owner as its scope ("vsr's tests: the C test suite under
  `test/`, its flakes and the tiers' reds").
- **Its owner:** an owner (section 3), or none.
- **A project's areas,** at most 16, in order, come from one of two
  places, read in each decision that reads them, from what stands then:
  - **the home's file,** where the project's home repository revision,
    its last good one, holds `.temper/areas.toml`
    (`forge/temper-dir.md`, 3; `../protocol/areas-file.md`): the file's
    areas in its order, each its `name` and `words`, and its owner the
    `owner` of kind 14's entry of the same name, or none where kind 14
    has no entry of it. Kind 14's names and words, and its order, are
    ignored; an entry whose name the file lacks owns nothing. A file
    holding no area gives the project none;
  - **else kind 14,** its areas as their owners wrote them
    (`../protocol/configuration/settings-kinds.md`, 1): a home with no
    file, no home, or a home not read yet.

  With none, every finding is the triager's.
- **Changed by a landing, where the file holds them:** a change of the
  home that edits `.temper/areas.toml` adds, removes, renames, reorders
  or rewords areas, checked before it lands as every method file is
  (`forge/temper-dir.md`, 4), and taken by the read after it lands. A
  landing that moves the project's areas moves the findings they concern
  as a save of kind 14 does (section 5, *An owner changed*).
- **Kind 14 while the file holds them** sets their owners alone. A kind
  14 value is judged, entry by entry, against the value stored: an entry
  kept as stored, or removed, is good, a stale one among them; an entry
  added, or one that differs from the stored entry of its name, is good
  where the file holds an area of its name and its `words` are the
  file's for it; any other is refused, the first in the value's order,
  ``area `AREA`: PROJECT's areas are in HOME's .temper/areas.toml at
  COMMIT12: change them by a landing; an entry here sets the owner of an
  area the file holds, with its words``, AREA the entry's name, PROJECT
  the project's name, HOME the home's `OWNER/NAME`, COMMIT12 the
  revision's commit's first twelve hex digits. A removal or
  a reset of the whole kind is always good. It is judged where kind 14's
  owners are, at an apply and at a proposal's acceptance.
- **Else changed as any setting:** by the project's owners, or by
  proposal (jig's `domain/engine/settings-proposals.md`, 1). Handing an
  area to a role, or back, is a change of its owner, where the file
  holds the areas too. A standing role may propose a change of its own
  area's words (`agent/standing.md`, section 5): as a change of the
  home's `.temper/areas.toml` where the home holds one, else as a
  proposal of settings. An area removed leaves its findings' `area` as
  written, and their owner falls to the triager by section 4's chain.
- **Moving to the file is a landing:** Ask temper writes kind 14's names
  and words out as a file (`../protocol/areas-file.md`, 5) and proposes
  it as a change of the home (`agent/ask-temper.md`); an owner may write
  it by hand. Nothing rewrites the file or clears kind 14 by itself, and
  kind 14's entries keep their owners, by name, once it lands.

## 3. Owners

- **An owner** is one of four:
  - `task N`: a task of the project, a standing role or any other, such
    as a person's chat (`findings.md`, section 6);
  - `party N`: a person, or a service (`../client/ctl/README.md`,
    section 7), with a role in the project;
  - `role N`: a role of the project's people, whoever holds it, role 0
    its owners (jig's `domain/people/README.md`);
  - `charter N`: the project's standing role run by charter N, so that a
    way can name its triager before the role is started (section 6); or
    `charter NAME`, its kind by name (`../draft/ways.md`, 7.2), the
    charter named NAME (jig's `domain/engine/settings.md`, 1, Names).
    An owner keeps the name as written, never its number: a kind is a
    named charter, and a project's own charter, which has a name and no
    number (`../draft/ways-charters.md`), is named the same way.
- **Where it stands,** each owner gives a holder, a task, a party or a
  role: `task N` while task N is live; `party N` while the party holds a
  role in the project; `role N` always; `charter N` while a live task of
  the project labelled 3 (`agent/standing.md`, section 2) runs under
  charter N, the one with the lowest number; `charter NAME` as `charter
  N` of the number the newest settings give that name, and none while
  no charter has it, as after a rename. An owner that does not
  stand gives none.
- **Judged when saved** (`../protocol/configuration/settings-kinds.md`, 1):
  `task N` must be a live task of the project, `party N` a party with a
  role in it, `role N` within jig's `authority.roles`, `charter N`
  within 1 to 64, a charter's numbers (jig's `domain/engine/settings.md`,
  1), read by the root from the core as a way's template is, and
  `charter NAME` a name in its form alone, as `charter N` is judged by
  its range alone, so that an area may name a kind before its charter
  is set. What stands later is `areas.md`, section 4's to read.

## 4. Who owns a finding

- **One pure rule,** `owner(area, areas, triager, stands)`, gives the
  holder of a finding from its area, the project's areas, its triager
  and what stands:
  1. its area names one of the project's areas (section 2) whose owner
     stands: that owner's holder; an area with no owner stands for none;
  2. else the triager, set and standing: its holder;
  3. else role 0, the project's owners.
- **Always exactly one,** and never stored: the forge keeps a finding's
  area, and the root reads the rule at each act and each read, so a
  change of kind 14 or 15, a landing that moves the home's
  `.temper/areas.toml`, a task's end or a member's leaving moves the
  findings it concerns in the same decision, with nothing to reconcile.
- **A project with no standing role and no setting** keeps its people
  as the owners of everything, as at Pair: every finding is role 0's.

## 5. Routing

- **Filed with an area** of the project: its owner's at once, state
  `new`, with no agent's run. An area the project lacks refuses the
  filing, naming the project's areas. A person's word through Tell
  temper said on a standing role's page, its card on Team or its talk is
  filed with the first area that role holds
  (`../client/pages/needs-you.md`, 1, *Tell temper*, *Where it goes*).
- **Filed with none:** the triager's, state `new`. A red of no goal's
  (`after-landing.md`, section 7) and any other person's word through
  Tell temper (`../draft/whole-story.md`, section 2), its body naming the
  page it was said on, are filed so, but for a
  red whose landing brought a follow change, filed with the area its
  follow's owner owns where it owns one (`forge/follows.md`, section
  6).
- **Handed on:** the act `hand` names an area of the project and why,
  in a line of 1 to 200 bytes. It sets the finding's area, keeps it
  `new`, and its new owner hears it with the why. The triager hands on
  what it judges an area's; an area's owner may hand on what it judges
  another's.
- **Kept:** what fits no area the triager keeps, and triages as any
  owner does (`findings.md`, section 6).
- **A task holds it** (`finding-holdings.md`): in the decision that
  files, hands, routes or moves a finding to a task, the root starts the
  finding's holding at that task, whatever its news does, and the
  holding is what the task heard or not, owes, defers or settled
  (`finding-holdings.md`, 3 to 6). Its entry wakes the task at once and
  its brief lists it; the news below only wakes, and the findings'
  backstop signals again what stays unheard (`finding-holdings.md`, 7
  and 8).
- **A task hears** through the project's findings topic
  (`forge/topics.md`, 1.1): in the decision that files or hands a
  finding to a task, the root subscribes that task to `findings {
  project }` if it isn't already, as it subscribes a goal to its
  landings, and gives it the news, class `Wakes`, its wake policy
  pacing it (a standing role's news waits up to 30 minutes,
  `agent/standing.md`, section 2). Its words, cut to the deployment's
  `tasks.message_bytes`, the body first:

  ```
  Finding P/N is yours: TITLE
  KIND, SEVERITY, area NAME
  Handed on by WHO: WHY
  BODY
  ```

  `P/N` the project's and the finding's numbers; `no area` where it has
  none; the third line for a hand-off alone, `WHO` as `task N` or
  `party N`; the body cut from its end, marked `[cut]`.
- **Its subscription takes the holder's room as any does.** The root
  asks for it as an ordinary topic, in the task's one room of
  `tasks.subscriptions` and one more, where tasks, topics and timers
  count alike, in any order (jig's `domain/tasks/messages.md`, 4). So a
  triager waiting on four people's answers in stock holds the findings
  topic too, whether it watched them first or took the topic first.
  A holder whose own subscriptions fill the room is refused it as any
  topic is, and has no news, as below. Finding news is
  queued separately while the task's inbox has room. When it lacks
  room, news falls back to the merged slot reserved by the subscription
  (jig's `domain/tasks/messages.md`, 2), where a later finding's news
  replaces it: harmless, since each finding is its holding, not its
  news. A goal a finding is routed to
  is subscribed the same way (`findings.md`, section 6).
- **A finding never waits on it.** A filing, a hand-off or a route is
  written whatever its holder's room, and refused only for its own
  (`findings.md`, section 4). Where the subscription can't be made,
  the holder's room or its inbox having no room for its slot, or the forge's
  subscriptions full (`forge.subscriptions`), the finding is written
  and its holder gets no news: its holding is delivered all the same,
  offered by its entry and its brief (`finding-holdings.md`, 3), its
  `finding` tool's `list` (section 7) shows it, and its next finding
  asks for the subscription again. A task keeps the subscription until it ends. One without it,
  as a task that held findings before this rule or one whose run
  unsubscribed it, is subscribed at its next finding, under the number
  the forge keeps for it where it keeps one.
- **A person hears** in Needs you: a party's `new` findings whose holder
  is that party, or a role they hold, are listed for them by the forge's
  `findings` read with `mine` (`../client/forge/records.md`), each a card
  (`../client/pages/needs-you.md`, 1). Nothing is sent: the card
  leaves when the finding leaves `new` or stops being theirs.
- **An owner changed** by a save of kind 14 or 15, or by the save of a
  home's revision whose project's areas (section 2) differ from those
  before it, in their names, words, order, owners or place: in the
  decision after the one that saved it, each task holding open findings,
  `new` or `backlog`, that it didn't hold before the save hears one news,
  `Findings on project P are yours now: N1, N2, …`, their numbers in
  order, cut to `tasks.message_bytes` with `and K more`, through the
  same subscription, made as above. Each moved finding's holding moves
  in that decision: its old holder's settled, its new holder's started
  where it is a task (`finding-holdings.md`, 3 and 5).

## 6. The triager

- **Kind 15,** an owner, or none. With none, or one that does not stand,
  the project's owners triage (section 4).
- **Its work:** it reads each finding that is its own against the
  areas' words and its own rules, and hands it to the area it fits,
  with why in a line, or keeps it and triages it: one short run an
  item. A project changes how it routes by changing words, the areas'
  or the triager's rules.
- **Its groups** (`../draft/home-for-a-person.md`, 5): of what it
  keeps, the triager groups the findings that one act would settle, by
  what they are, and asks a person one question a group with
  `escalate` (`escalations.md`): "Should goals fix three bugs in temper
  that each have a clear fix?" Code makes the question's person
  task in the line form (`agent/agents.md`, 2), with a `Findings:` line
  naming the group's findings and a `Group:` line its plural noun and
  phrase; its context says what they share and what the choices weigh;
  its choices are its acts over the group, the one it recommends first:
  "A goal for each", "One goal for all three", "Backlog them", "Hand
  them to CI's owner". It writes them, and `decided`'s question and
  options, for someone who knows software but not the project's code:
  the question one sentence saying what's wrong and what to decide; the
  context at most four sentences, what happened, what it means for the
  project, and what it knows and doesn't; the work's own plain terms,
  with no file paths, function or type names, seeds, run, goal or
  finding numbers, tier names or shorthand of its own; figures rounded
  to read, "2.52 MB against a 2.3 MB limit"; each choice a plain act on
  one line. The card names the findings and marks the recommended
  choice, so its words do neither, and it carries the answer out
  itself, never asking its person to start a goal or to tell it a
  goal's number. So: "Should a goal fix repositories getting stuck
  when a permission check fails?", its choices "Fix it: let the check
  wait out an outage, and check stuck repositories again at restart",
  "Backlog it until a repository is seen stuck" and "Drop it". Code
  judges none of these words. Red findings are asked so where `repair` refuses
  them (`red-repairs.md`, section 2), `because` `class` after the
  class's refusal, which writes the asked row. A group whose choice
  starts goals for other findings is first judged by `decided`, kind
  `findings`, starting work on findings (`forge/attention.md`, 6), and
  no paths, since its choice starts work and changes no file itself:
  where it says Decided, the triager carries its recommended choice out
  and its person reads it under Decided for you, "Allowed: starting
  work on findings."; where it says Ask, the triager escalates the
  group, `because` `decision`, the call having written its row. So
  every group's need reads "Reached you because it starts work on
  findings, which asks you unless your dial is hands-off." on the stock's tables,
  Home says it once for them all (`../client/pages/needs-you.md`, 1,
  *Why it reached you*); to let the triager start that work, the project
  writes `findings` at `"decide"` in `.temper/ways.toml`
  (`forge/attention.md`, 6). The triager carries the answer out one act a finding
  (`findings.md`, section 6), with its `finding` tool and the goals it
  starts, and a reply in words as its person's direction. A finding
  alone, which no other shares an act with, is a group of one, its noun
  singular. Grouping is the triager's judgement, in its charter's words,
  its project's `triager` (`../protocol/role-file.md`, 3):
  code groups nothing and acts on no group but the escalation's
  findings, and a group is no record. The client draws such a question
  as a group's card (`../client/pages/needs-you.md`, 1, *A group of
  findings*).
- **A project names its triager** by kind 15; ways bring no standing
  roles, and temper brings none (`../draft/roles-as-code.md`, 4). A
  project that wants a triager writes its charter's file,
  `.temper/charters/triager.md`, and its role's file,
  `.temper/roles/triager.toml` (`../protocol/role-file.md`), which
  start it as they land (`forge/role-files.md`), and kind 15 names it.
  With none, the project's owners triage, as before.

## 7. Acts

| Act | Who may | What it does |
|---|---|---|
| `file` | a party with a role in the project; an agent task of the project, by its tool | a new finding, `new`, its owner by section 4, who hears it (section 5) |
| `hand` | the finding's holder, or a party of it; a project owner | its area set, its why kept, its new owner told |
| `route`, `backlog`, `drop` | the same | `findings.md`, section 6 |
| `repair`, `blame` | the same, on blamed red findings (`red-findings.md`, 3) | `red-repairs.md`, sections 3 and 4 |
| `escalate` | the findings' holder | a person task asking about them, made by code, holding them while it is open: `escalations.md` |
| `defer` | the task holding its live holding, its holder | its holding deferred until an answer it asked for or the end of a task of its own work, and why, six hours at most: `finding-holdings.md`, 6 |
| `return` | the task it is routed to, alone | back `new` to its owner by section 4, with why: `finding-acceptance.md`, 4 |
| `list`, `show`, `areas` | anyone of the project | the project's findings, one whole, the areas with their owners and holders |

- **A party of a holder:** the party itself; a party holding the role;
  for a task, the task alone, not its requester or its delegates. An
  outside party files and reads; it starts no work, and triages only
  what it owns (`../draft/standing-roles.md`, section 8).
- **Refused** in words: `finding P/N is not yours: its owner is
  HOLDER`; `no area NAME in project P; its areas: A, B`; `the project's
  findings are full: K new` (`findings.md`, section 9); and, to its
  holder, `finding P/N is in escalation E, still open`, for every act
  but `hand` and the reads while an escalation holds it
  (`escalations.md`, section 4). Never for the holder's room (section
  5).
- **Through** `temper ctl`'s `finding` group (`../client/ctl/tools.md`)
  and the agents' `finding` tool (`agent/tools.md`), each a request of
  the forge's family (`../client/forge/records.md`).

## 8. The world

- **Focused:** the owner rule on each of its three steps and each
  owner's standing; a finding filed with an area reaching its owner
  task as news with no agent's run, and a person owner's Needs you
  listing it; one filed with none reaching the triager; a hand-off
  reaching the area's owner with its why; a finding no area fits staying
  with the triager; an act by one who doesn't own it refused; kinds 14
  and 15 judged; a save moving open findings and telling their new
  owners; a triager watching `tasks.subscriptions` person tasks still
  waiting, taking a filed finding and a handed-on one and hearing each
  through the findings topic, whether its watches came first or the
  topic did; a holder whose room or inbox has no room for the
  subscription keeping the finding unheard.
- **Focused, from the file:** a home whose revision holds
  `.temper/areas.toml` gives the file's areas in its order, each owned
  by kind 14's entry of its name, an area with none falling to the
  triager, a stale entry owning nothing; a file with no area gives none
  whatever kind 14 holds; a home without the file, or not read yet,
  gives kind 14's; filing and handing judge names against the file's; a
  landing that moves the file moves the findings and tells their new
  owners, and a revision that leaves the areas as they were tells no
  one; kind 14 judged by
  each case of section 2 while the file holds the areas, its refusal's
  words pinned.
- **Fuzzy:** random areas, triagers, owners standing or not, filings,
  hand-offs and saves: after each step every finding has exactly one
  holder, the rule's, and each news went to the holder the rule gave
  in that step.

## 9. Open questions

- **A standing role handing work to another** beyond a finding, by a
  message or a change of areas (`../draft/standing-roles.md`, section
  12).
- **An area across projects,** for a follow's owner reading another
  project (`../draft/follows.md`).
