Contract: limits as settings, the overrides a person writes in jig's `limits` and temper's `temper-limits`, the operator's `limits-held` file, when a change applies, and the words a start, a refusal and a held task say; every deployment's owners and operators, `temper ctl settings`, the Limits page and Ask temper depend on it.

# Limits as settings

Every limit has its stock figure in the binary. An owner changes one by
asking temper, with `temper ctl settings` or from Needs you, as a
setting of one of two kinds, kept in the store and checked whole before
it is decided. No configuration file holds a limit
([`file.md`](file.md), 3.3).

## 1. In one page

- **Two kinds** (section 2): jig's `limits`, a kind of jig's core, holds
  overrides of jig's limits; temper's kind 22, `temper-limits`, holds
  overrides of temper's, `live_goals`, `tool_payload` and
  `transcript_memory` among them. Each value is a list of overrides, an
  override a name, a value and a reason. No override is the stock.
- **The store is the stock's** (section 3): the store's own figures are
  derived from the stock alone, sized for 100 live goals, so a start
  opens its store before it reads a setting, reads the two kinds, and
  only then sizes the engine. Every figure a setting gives must fit the
  store the stock sized, `live_goals` at most 100.
- **Checked whole, before it's decided** (section 4): a change or a
  proposal naming either kind is resolved and checked by the start's own
  checks at entry, and refused there naming the figure and what fails.
  So an accepted setting is one the next start takes.
- **At once, live or at the next start** (section 5): a raise of
  `transcript_memory`, `forge.tasks`, `forge.holds`, `forge.entries` or
  `forge.client.entries` is taken at once; a change of a live figure, a
  time bound or a ceiling every holder reads at each use, such as
  `checkout.remote_timeout_ms`, is taken at the next operation that
  reads it, with no restart; every other change, and every other
  lowering, at the next start. Each limit's row says which.
- **A limit reached names its setting** (section 6), and the work it
  held goes on by itself when room frees or the setting rises, and at
  every start.
- **What a person sees** (section 7): the deployment's Limits page lists
  every limit with its stock, its setting and its reason, the figure in
  force and whether a change waits for the next start; Needs you offers
  an owner the raise of a limit that holds work, in one act; Ask temper
  reads and proposes both kinds.
- **A start a setting can't take** names it, and an operator's file,
  `limits-held`, starts it at the stock with the figures it gives
  (section 3).

## 2. The two kinds

### 2.1 An override

| Member | What |
|---|---|
| `name` | a limit's dotted name, as the limits' names tables give it: 1 to 64 bytes of `a`-`z`, `0`-`9`, `_` and `.` |
| `value` | its figure, a `u64`, in the name's unit (a count, bytes or milliseconds) |
| `reason` | why it departs from the stock, 1 to 120 bytes of UTF-8, required |

- **A value is a list of overrides,** strictly ascending by name, so
  each name at most once, at most 256 of them. Each item of a settings
  file is the whole list: `{"setting": {"kind": "temper-limits"}, "set":
  [{"name": "forge.entries", "value": 16, "reason": "Keep a short
  outbox"}]}`.
- **A list's shape is judged alone first:** its count, each name's
  bytes, the order, and each reason, the fault naming the position of
  the first override that fails, or the count. Whether a name is a limit
  and its value a figure the start takes is the entry check's (section
  4).

### 2.2 jig's kind, `limits`

- **A kind of jig's core,** one setting with no number, as the rules
  are: a list of overrides of jig's names. Its default is the empty
  list.
- **The core keeps it and never applies it.** The core checks its shape,
  keeps it, and shows it in the settings documents and reviews; applying
  it is the application's, at its start, by name, with the checks a
  limit's override always had, its problems naming the setting (section
  3).

### 2.3 temper's kind, 22, `temper-limits`

- **One setting** of the deployment's scope, number 1, naming no
  charter, its value a list of overrides of temper's names. Its default
  is the empty list.
- **Three of its names are figures nothing else sizes:**

  | Name | Unit | Stock | What | Applies |
  |---|---|---|---|---|
  | `live_goals` | count | 40 | the most goals live at once, at most 100, the live goals the store is sized for (section 3); the counts derived from it scale with it | at the next start |
  | `tool_payload` | bytes | 63,740 | the least of P, the largest piece a tool writes: P is the larger of it and the payload the `agents` setting names, so the stock's P is its agent's, and the carriers derived from P follow it | at the next start |
  | `transcript_memory` | bytes | 1,073,741,824 | the memory the runs' transcripts and turns may take while work prepares, not the process's: new work waits to prepare while what the root holds is past it | at once |

- **Two of its names are caps one job or one person holds** of the
  deployment's workers, one figure for every project:

  | Name | Unit | Stock | What | Applies |
  |---|---|---|---|---|
  | `forge.hook_timeout_max_ms` | milliseconds | 3,600,000 | the ceiling on any hook's time, and a merge or close job's deadline, from 1,000 to 86,400,000; a worker's items carry it in whole seconds, rounded up | live, read at each run's and job's start |
  | `forge.live_copies_per_person` | count | 16 | the live copies one person may hold in a project, from 1 to 1,024 | live, read at each copy's start |

- **One of its names bounds a project's files:** the most a role's
  file may give its role each period, the project choosing its roles'
  budgets and the deployment the ceiling:

  | Name | Unit | Stock | What | Applies |
  |---|---|---|---|---|
  | `forge.role_budget` | spend units | 10,000, 100 as `temper ctl` prints an amount | the most a role's `budget` may hold each period, at least 1; a role's file past it is a fault naming both, and a tree holding one doesn't land and isn't taken | live, read at each judgement of `.temper/` |

  A figure lowered below a role's budget leaves that role as it is, and
  the next revision of its home, or a change checked before landing, is
  refused until its file is.
- **Its other names** are temper's limits by their dotted names, as the
  `limits` reference page lists them.

### 2.4 The two lists as one

- **jig's names and temper's are disjoint,** so the two kinds read as
  one list by name: the Limits page, a review and `temper ctl settings
  show` list both kinds' overrides together, by name.
- **Which kind a name is in** is the names table that holds it: a
  proposal or a change naming one of jig's names in `temper-limits`, or
  the reverse, is refused at entry, naming the kind it belongs to.

## 3. At a start

- **The store is sized from the stock alone, for 100 live goals:** its
  keys', values', pages' and the like bounds are derived from the stock
  with no setting, with `live_goals` at the store's figure, 100, not the
  stock's 40. Neither kind can move them: a store's open replays its log
  and snapshot under these figures. Its bounds are admissions, not
  allocations, so at rest the larger store costs nothing, and an
  existing store opens at them with its format unchanged.
- **`live_goals` at most the store's.** The start refuses a `live_goals`
  past 100 before the store's sizing, naming the store's figure:

  `live_goals (setting temper-limits): 101, past its bound of 100, the most live goals the store is sized for; put limits-held in the data directory to start at the stock`

  and the entry check (section 4) refuses a change or a proposal setting
  it in the same words. Within it, a count overridden past what its live
  goals scale to still meets the store's own check, naming its setting
  and the store's figure it passes: `tasks.project_goals (setting
  limits): the store's map value, N bytes, past its bound of M bytes`,
  then the same ending.
- **So the start reads its settings before it sizes anything else:**
  1. it opens the store at the stock's figures;
  2. it reads the two kinds' current values; a first start, or a kind no
     change is over, reads the empty list;
  3. it resolves the limits (below), checks them whole, and builds the
     engine with them;
  4. it restores.
- **The order of the resolution:**
  1. the stock: jig's, with temper's figures over it;
  2. `live_goals` and `tool_payload` from temper's kind, or the stock's;
  3. the derivations, from the agent's largest turn, P and `live_goals`;
  4. jig's kind's overrides over jig's limits, by name, and temper's over
     temper's;
  5. the figures that follow others of the same set, unless overridden;
  6. the start's checks, and the store's.
- **Its refusals name the setting:** each names the limit and where its
  figure came from, `tasks.tasks (setting limits)`, `forge.entries
  (setting temper-limits)` or `forge.entries (the stock)`, then the
  words for what fails. A figure past the store's names the store's
  figure it passes. A start refused by a setting ends its words with
  `put limits-held in the data directory to start at the stock`.
- **A name a release no longer has** is left out: the start says once
  on stderr `limits: <kind> names <name>, which is no limit of this
  release; it is left out`, the Limits page shows it so, and the start
  goes on.
- **What the store holds past a lowered figure** refuses the start,
  naming the setting, its figure and what is held, in the setting's own
  units: the least figure of that limit that admits the record. A
  lowering is the owner's to make when the work has drained.
- **`limits-held`,** a file in the data directory, starts an engine
  that a setting would refuse. Each line is `NAME VALUE`, a limit and a
  figure. While it is there, the start takes neither kind's overrides:
  it resolves the stock with the file's figures over it, says once on
  stderr `limits held: <path>; the limit settings are not taken; remove
  it and restart to take them`, and the Limits page shows every setting
  as waiting for the next start. The owner then changes the setting, the
  operator removes the file and restarts. A line naming no limit, or a
  figure the start's checks refuse, refuses the start, naming its line:
  `limits-held line 2: ...`.
- **`temper-engine`'s stopped tools** `checkpoint`, `restore`,
  `upgrade --back` and `upgrade --workers` take `limits-held` as a start
  does.
- **`upgrade --check` sizes its engine as a start does,** from its
  copy: it reads the copy's two kinds, or takes `limits-held`'s figures
  in their place, so it refuses what a start over the copy would refuse,
  in a start's words, and passes what a start would pass.
- **A box** resolves its engine from the two kinds, and its worker takes
  its limits from its engine, as a worker alone does.
- **A forge command alone,** `temper-box forge prepare|run` and the
  runner it starts, opens no store, so it reads neither kind and takes
  the stock's `setup.` figures.

## 4. A change

- **Checked at entry, whole.** A party's change of settings or settings
  proposal, and a run's `propose_settings`, naming an item of either
  kind, is checked before the root sees it: the limit settings in force
  with the request's items over them are resolved and checked by the
  same function the start runs (section 3). A failure refuses the
  request there: a party's as judged, its `at` the item, its setting the
  item's and its words the start's; a run's with the start's words. A
  name no names table holds is refused the same way, naming it.
- **So the next start takes what an owner accepted.** A proposal is
  checked when it is made, against its revision; any newer revision
  withdraws it, so its acceptance needs no second check. The next start
  checks the whole, and `limits-held` covers a start it refuses.
- **What is taken at once:** once a revision naming either kind is
  durable, the limits are resolved again. When every figure the revision
  moved is a raise of one of 5.1's or a change of one of 5.2's, the
  engine takes the new figures at once, whole. Otherwise it takes the
  revision's live figures alone, and none of the others until the next
  start; the Limits page shows those waiting. A lowering of one of 5.1's
  figures is never taken at once; a live figure is taken either way. So
  the figures in force are always a resolution the start's checks
  passed.
- **Example.** The figures in force hold the stock's
  `checkout.remote_timeout_ms` 60,000; a revision sets `live_goals` to
  60, which waits for the next start. A later revision sets
  `checkout.remote_timeout_ms` to 600,000 too: its live figure is taken
  at once, and `live_goals` still waits. Lowered to 30,000 later, it is
  taken at once again.
- **What a take reaches:** the engine sends its workers their figures
  again, and every worker takes its live figures at the next operation
  that reads them.
- **jig's kind is taken at the next start,** all of it but its live
  figures (5.2).
- **`limits-held` takes nothing at once:** while it's there, no figure
  is taken at once or live.

## 5. When a change applies

### 5.1 A raise taken at once

`transcript_memory`, `forge.tasks`, `forge.holds`, `forge.entries` and
`forge.client.entries`, all temper's: a raise is taken at once by
everything that holds a copy, and the work held on a raised limit goes
on (section 6).

### 5.2 A live figure

- **What is live:** a time bound or a ceiling that every holder reads
  at each use, as an operation begins, and that sizes no table, no
  carrier and nothing a worker's link agrees at its opening. A change of
  one, a raise or a lowering, is taken at once, and each holder's next
  operation runs under it; one in flight keeps what it began with. No
  restart is needed, and none of them cuts a run.
- **The live figures:**

  | Limit | Kind | Read at |
  |---|---|---|
  | `checkout.remote_timeout_ms` | temper's | each git operation of a worker's checkout that reaches the forge |
  | `checkout.local_timeout_ms` | temper's | each local git operation of a checkout |
  | `checkout.reds_read_ms` | temper's | each read of a check's inherited reds |
  | `checkout.rerun_processes` | temper's | each check's reruns |
  | `checkout.preparations` | temper's | each preparation's admission |
  | `checkout.message_bytes` | temper's | each commit message a save or a delivery writes |
  | `git_component.stdout_bytes` | temper's | each git process |
  | `git_component.stderr_bytes` | temper's | each git process |
  | `git_component.read_bytes` | temper's | each read of a workspace's file |
  | `git_component.sweep_entries` | temper's | each page of a workspace's sweep |
  | `git_component.sweep_bytes` | temper's | each page of a workspace's sweep |
  | `forge.hook_timeout_max_ms` | temper's | each run's and job's start |
  | `forge.live_copies_per_person` | temper's | each copy's start |
  | `forge.role_budget` | temper's | each judgement of `.temper/` |
  | `link.handshake_ms` | jig's | each handshake |
  | `link.hello_ms` | jig's | the engine's wait for each opening's hello |
  | `link.stall_ms` | jig's | each stall deadline, on either side of a link |
  | `link.backoff_ms` | jig's | a worker's next redial wait |
  | `link.ceiling_ms` | jig's | a worker's next redial wait |
  | `link.proved_ms` | jig's | a worker's next proving of its link |
  | `link.busy_ms` | jig's | a worker's next span of *busy* refusals |
  | `hub.event_bytes` | jig's | each event of a run at a worker's hub |
  | `hub.accounts` | jig's | each assignment's accounts at a worker's hub |
  | `hub.turn_queue_bytes` | jig's | each turn a worker's hub queues |

- **Checked as a start checks them,** by the engine and by each worker
  against its pinned agent, since a ceiling such as
  `checkout.message_bytes` or `hub.event_bytes` must still fit what the
  agent was built with.
- **Not live, though a time bound:** `link.ping_ms` and
  `link.silence_ms`, which make the stop bound a worker's hello states,
  and the engine's own time bounds, which its children copy at
  construction.

### 5.3 Every other limit

Every other limit is taken at the next start. Each limit's row says
which: `at once` for 5.1's, `live` for 5.2's, `next start` for the rest,
as the `limits` and `limits-engine` reference pages show in their
Applies column.

## 6. A limit reached

- **The hold names its setting.** A forge step refused on a count holds
  its task with words of this form, the branch and repository it was
  working on before them:

  `forge.entries is 8, and this needs 9: a limit in temper-limits. Ask temper to raise it, or raise it from Needs you. This goes on by itself once room frees or the limit rises.`

- **The held work goes on by itself.** The forge keeps each task it held
  on a limit, with the limit, what it needed and its hold's revision,
  across a restart, and ends that hold, so the task's work retries as a
  person's release would, when:
  - room frees on that limit, the oldest first, as many as now fit;
  - the limit rises at once (section 5), every one waiting on it;
  - the engine starts, every one, since the start may have taken a
    raise.

  A task whose work needs more still is held again, with a new revision.
  A hold its task's person released or cancelled meanwhile is no longer
  kept.
- **jig's live tasks** name their setting, `tasks.tasks` and its kind,
  to a run and to a client. A procedure waiting for room goes on when
  room frees, and after the next start.

## 7. What a person sees

- **The Limits page,** the deployment's, lists every limit, jig's and
  temper's together by name: what it bounds, its unit, its stock figure,
  its setting's figure and reason when one is over it, the figure in
  force, when a change applies (`Raises apply at once`, `Changes apply
  live` or `Raises apply at the next start`), and "at the next start"
  when the setting differs from the figure in force.
  `transcript_memory`'s row shows the bytes the root holds against it.
  The settings page links to it.
- **Needs you offers the raise.** A held task's card whose hold is on a
  limit shows the limit, its figure and what was needed, and, for an
  owner, the raise in one act: `Raise forge.entries to 16`, which sends
  a change of `temper-limits`, its list with that override set and the
  reason `raised for task N, which needed M`. The figure is the least
  round figure (d × 10ⁿ, 2ⁿ or 3 × 2ⁿ) at least twice the limit's figure
  and at least what was needed. A person who is no owner reads that an
  owner can raise it, and can ask temper.
- **Ask temper** reads both kinds in `see settings` and on the
  `settings-fields` and `limits` reference pages, and proposes a change
  of either with `propose_settings`, for an owner to accept. Listeners
  and workers stay the operator's.
- **`temper ctl settings show`** prints both kinds' lists, and `settings
  apply` takes items of `limits` and `temper-limits`.
- **The reference pages** `limits` and `limits-engine` give each limit
  its setting's kind and when a change applies; `settings-fields` gives
  both kinds' items.
