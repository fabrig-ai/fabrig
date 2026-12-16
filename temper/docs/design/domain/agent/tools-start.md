# A start in the run's words

Provisional, 2026-12-03, from `../../draft/ways-only.md`, 5.2 and 5.3
(its part O2). The run's `start` tool: how a standing role starts work
in a way its grant names, and how an agent in a way's work starts a
recipe its recipe `delegates`, with one tool whose declaration names no
kind of work, each choosing by the words its brief lists. It takes the
place of `goal` (`tools-goal.md`) and `change` (`tools-change.md`) for
those two callers. A way's resolution, a work's record and a role's
grant are `../ways/README.md`'s (2, 6 and 10); the declarations' offer
and bounds, `declarations.md`'s.

## 1. Who is offered it

- **Two callers,** each where its charter names the delegate family and
  its authority holds it (`declarations.md`, 1): a **standing role**, a
  run whose task is ended by standing (`standing.md`, 1), and **an agent
  in a way's work**, a run whose task belongs to a piece of work whose
  root keeps recipes (`../ways/README.md`, 6). Each is declared `start`,
  and neither `goal` nor `change`. A role is in no work, so no run is
  both.
- **Every other run,** a chat, Ask temper, an advisor, is declared
  neither `start` nor `goal` nor `change` (`../../draft/ways-only.md`,
  3.3): it makes no work, and its `delegate` and `propose` make none
  (`../ways/roots.md`, 3).
- **A run in flight keeps what it was declared** (`declarations.md`, 1):
  a role's or a way's run declared `goal` and `change` by the build
  before calls them, and the root answers them as before (5); a chat's
  so declared is refused (`../ways/roots.md`, 3). A `start` from a run
  that is neither caller is refused before anything is made: ``start:
  this task is no standing role and has no work with a way``.
- **What it makes, it makes as `goal` and `change` did** for the same
  caller: the same delegate, authority, funding and answer, from the same
  resolution (`../ways/README.md`, 4 and 6, and `../ways/roles.md`, 1). What changes is the
  door: one tool, a recipe or way chosen by name whatever its executor,
  and the members only one executor takes refused on another (2).

## 2. The call

`start` takes the members below, in one of two forms: one start's
members, or `batch`, several starts, each an object of every member but
`batch`, made as one batch, all of them or none (jig's
`domain/tasks/README.md`, section 4), the answer naming each one's task
in the batch's order. A call names `words` or `batch`, never both, and
`batch` holds at least one; a member beside `batch` is refused as it is
decoded, naming the first in the table's order: ``host call member
belongs in each start, not beside batch: way``, as `change`'s `changes`
(`tools-change.md`, 1).

| Member | Its value | Whose |
|---|---|---|
| `words` | the complete brief, its first line a title for a person (`charter.md`, 4) | both |
| `way` | a way's name: one the role's grant names; left out, its default | a role's |
| `into` | a task number: refused (3) | a role's |
| `ci`, `up_to_date` | booleans, for the work's landings into `base` | a role's, as its grant gives |
| `approvals` | `[{"role": "owner" \| N, "people": N}]`, `[]` for none | a role's, as its grant gives |
| `priority` | a whole number, the lower first | a role's, as its grant gives |
| `deadline` | seconds from the call, at least 1 | a role's, as its grant gives |
| `recipe` | a recipe's name: one the caller's recipe `delegates`; left out, the one there is | running work's |
| `advisor` | `true`: an advisor, of no recipe (4) | running work's |
| `agree` | `true`: the agent asks its requester to agree its plan first | an agent's start |
| `repository` | owner/name | a change's start; a role's, too, where its way's start holds a branch |
| `name`, `after`, `merge`, `repairs`, `producer`, `llm` | as `change`'s same members (`tools-change.md`, 1) | a change's start; `name` any start's |
| `wake` | `true`: the task this start makes is marked `wake`, its result waking the caller whatever its policy; left out, `false`; a start answered with a proposal marks nothing (jig's `domain/tasks/messages.md`, 3; `declarations.md`, 4, *Version 29*) | any start's |

- **No `landing` and no `branch`:** a way's recipe says where its change
  lands and from what branch (`../ways/README.md`, 6), and neither
  caller holds a branch of its own to hand in.
- **A plan's members,** `name`, `after`, `merge`, `repairs`,
  `producer` and `llm`, are declared and admitted only where the run's
  authority holds the control family, as `change`'s
  (`tools-change.md`, 1, *Who may set them*).
- **`questions`,** no member from version 30 (7), is read as `change`'s
  (`tools-change.md`, 1), from any caller, on any way or recipe:
  `"up"` ignored with the answer's line, any other value refused.
- **A member the start can't take** is refused before anything is made,
  naming the member, the way or recipe, and its executor, in the words
  of the caller's section (3, 4).
- **Funding:** the starts of one call share half of what the run's
  budget has left, equally, refused when a share is no more than a run's
  minimum, as `change`'s batch shares it (`tools-change.md`, 1).
- **The answer** is `goal`'s and `change`'s: the tasks made, in order,
  or for a role's gathering, the proposal (`../ways/roles.md`, 1).

## 3. A standing role's start

- **A way its grant names,** or left out its default, the first way its
  grant names that the project offers and that isn't a landing exit;
  with no grant, the project's default alone (`../ways/README.md`, 2, and `../ways/roles.md`, 1
  ). Every project has ways, the stock's where its home holds no
  `ways.toml` (`../../draft/ways-only.md`, 3.2), so a role's `start`
  always starts a way: none runs with no way.
- **What it makes is what the way's start makes,** the role its
  requester, its values the work's own within its grant, a gathering
  proposed to its person, each as `../ways/roles.md`, 1 says, in its
  order of refusals and its words, each saying that the role asks its
  person.
- **Members only a change takes** (2) on a way whose start is no
  change are refused in 10's words: ``producer: way `goal` starts with
  an agent; only a change takes a producer``.
- **Running work's members** are refused, naming the member: ``recipe:
  a standing role is in no work; omit recipe and use way``, and the
  same for `advisor` and `agree`.
- **`into` is refused:** adding a task to a gathering's work is its
  person's own act, made beneath the gathering's root as the party's
  delegate (`../ways/README.md`, 2), which no task makes and no proposal
  carries (`jig/docs/design/domain/tasks/proposals.md`, 5): ``into:
  adding to task 812's work is its person's; ask your person to add it
  with `temper ctl work start --into 812` ``
  (`../../client/ctl/ways.md`, 1). The draft gives a role `into`; this
  departs from it (`../../draft/ways-only.status.md`).

## 4. Running work's start

- **A recipe its recipe `delegates`,** whatever its executor: an agent,
  a change or a person, made from the work's record along that edge,
  within its `at_most` (`../ways/README.md`, 6). Left out, the one
  recipe its recipe delegates. None, several, or a name its recipe
  doesn't delegate, is refused naming those it does: ``in way `goal`,
  name one of the recipes this task can start: change``.
- **Each executor's members,** checked as the tool that made it checks
  them today: a change's as `change`'s in a way's work
  (`tools-change.md`, 1), an agent's as `goal`'s with `recipe`
  (`tools-goal.md`, 1), a person's its words alone. A member another
  executor takes is refused, naming the recipe and its executor:
  ``questions: recipe `survey` is an agent; only a change takes
  questions``; ``agree: recipe `change` is a change; only an agent takes
  agree``.
- **A role's members** (2) are refused as they are from any run that is
  no role: ``way: a standing role starts a way with this member; a
  person starts one with temper ctl``.
- **An advisor stays a leaf:** `advisor` makes one, of no recipe, along
  no edge, as `goal`'s `advisor` makes it, for the runs it admits
  (`tools-goal.md`, 1): reads alone, no delegation, so it is offered no
  `start` and starts nothing. With `recipe`, refused: ``an advisor is a
  leaf: omit recipe``.

## 5. What a brief lists

Each turn's brief of a run declared `start` holds one section listing
what it may start, as a chat's brief lists its exits
(`../copies/README.md`, 4), so a run chooses by the way's own words, and
its charter says so. Each section is cut within the brief's room
(`brief.read_bytes`), as *Exits* is.

### 5.1 A role's *Ways*

- **From the project's newest revision,** as the role's start resolves:
  a line per way its grant names, in its `Ways:` order, that the project
  offers and that isn't a landing exit; with no grant, the project's
  default alone.
- **A line:** ``- `NAME`[, your default]: HEADLINE. [LINE ]Starts with
  SUBJECT[; takes INPUTS].``, the parts in brackets only where they
  apply: `, your default` on the role's default; LINE the way's `line`,
  then a space; SUBJECT `an agent`, `a change`, `a person`, or `a
  gathering, which start proposes to your person`; INPUTS what its start
  takes, `repository` and `priority`, as `way list` prints them
  (`../../client/ctl/ways.md`, 2), joined by `, `. The lines are joined
  by a line feed. The stock's `change`, for one:

  ```
  - `change`, your default: Change. Describe a change. One agent writes it, another reviews it, and temper lands it. Starts with a change; takes repository, priority.
  ```

- **Or one line:** ``- None: no way your grant names is offered here;
  ask your person.``; with no grant and no default,
  ``- None: this project offers no way a start can name; ask your
  person.``; where the grant doesn't read, ``- None: your grant doesn't
  read: line N: WHY; ask your person.`` in the grant's fault's words
  (`../../protocol/way-reader.md`, 1.2); and where the project's `.temper/`
  could not be read, ``- Ways unavailable: this project's `.temper/`
  could not be read.``.

### 5.2 Running work's *Recipes*

- **From the work's record,** never the newest revision, since running
  work keeps its way (`../ways/README.md`, 9): a line per recipe its
  task's recipe `delegates`, in the record's order.
- **A line:** ``- `NAME`, SUBJECT[, at most N].``, SUBJECT `an agent`,
  `a change` or `a person`, and `, at most N` where its edge sets
  `at_most`. A recipe delegating nothing gives one line, ``- None: your
  recipe delegates no recipe.``. Fabrig's own `goal` way's agent, for
  one:

  ```
  - `change`, a change.
  ```

## 6. The declaration

- **Its description:** "Start a granted way or delegated recipe. Set
  wake to hear its result regardless of policy.", which since version 29
  (`declarations.md`, 4) names 2's `wake` mark. Each
  caller is declared the members of 2 that are its own and both callers',
  each described within 120 bytes (`declarations.md`, 2).
- **No declaration names a kind of work** where `start` is declared:
  neither `start`'s description nor any member's says "goal",
  "milestone" or names the `goal` or `change` tool. "Change" and
  "branch" stay temper's words for what it does on a forge
  (`../../draft/ways-only.md`, 6.4), and `agent`, `change`, `gathering`
  and `person` its executors' names.
- **`delegate` says where work starts:** to a run declared `start`, its
  description is "Batch direct delegates within authority. tracked
  {priority}: lower first. To start work, call start."; and a refusal that
  tells any other run that a repository change is `change`'s
  (`tools-change.md`, 1) tells it ". To start work, call start." instead.
- **The `host-tools` page** renders `start`'s whole form, both callers'
  members, and its offer line, "Offered where the run's charter names
  the delegate family and its authority holds it, to a standing role or
  a run in a way's work."; `goal`'s and `change`'s say "to any other run"
  in that place (`../../protocol/documentation.md`, 8).

## 7. The contract

- **Version 22** adds `start`'s line to the host tools' contract
  (`declarations.md`, 4; `../../protocol/wires.md`, 7); `goal`'s and
  `change`'s lines stay as they are, so a call of either from a run of
  version 21 decodes as before, with no adapter.
- **Version 30** drops `questions` from `start`'s line
  (`declarations.md`, 4); a call of an earlier version naming it is
  read as 2 says.
- **No store layout and no client wire moves:** a start's task is made
  as the tool before it made it, and its brief's section is text the
  engine writes.

## 8. Testing

Focused, in temper's engine world and `temper-engine-smith`'s step
tests.

- **A role:** a triager granted the stock `goal` and `change` starting
  each by name, and its default, the grant's first, with no `way`; one
  with no grant starting the project's default and refused a named way;
  a value its grant gives set, one it doesn't refused, and `priority` and
  `deadline` each way; a gathering proposed to its person; `into`,
  `recipe`, `advisor` and `agree` refused in their words; a project with
  no `ways.toml` starting the stock's.
- **Running work:** an agent whose recipe delegates a change recipe and
  an agent recipe starting each by name, and both in one batch; no
  `recipe` with two delegated, a recipe it doesn't delegate, and a
  change's member on the agent recipe, each refused in its words; an
  advisor made a leaf, and one naming a recipe refused; a role's member
  refused.
- **The old doors:** a run neither caller refused its `start`; a role's
  and a way's `goal` and `change` calls answered as before.
- **Declarations:** a standing run and a way's run declared `start` and
  no `goal` or `change`; any other declared `goal` and `change` and no
  `start`; no declaration declared beside `start` naming a kind of work
  (6); charter 5's offer exact and within its bound (`declarations.md`,
  3); the contract's version 22 byte for byte; the `host-tools` page.
- **Briefs, byte for byte:** a role's *Ways* in its grant's order with
  its default, each SUBJECT and INPUTS, and each one-line form; a way's
  agent's *Recipes*, with `at_most` and with none; each cut within its
  room.

## 9. Open questions

None.
