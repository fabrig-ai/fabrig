# temper's stock defaults

The binary holds them, and gives them to jig's builder as `Config`'s
defaults at each start (jig's `domain/engine/settings.md`, 1); `temper-box
init`'s document carries none of them (`../setup/init.md`, 6).

## 1. Settings and their defaults

Moved to [`stock-settings.md`](stock-settings.md), section 1.

## 2. Stock charters and project settings

- **Kind 9, each stock charter's words,** given to the forge at each start
  beside kind 3's, each a line in the person's terms, as How work runs'
  Roles says it after when the role runs (`settings-kinds.md`, 1):

  | Charter | Its words |
  |---|---|
  | 2, the implementer's | makes each change, repairs it and resolves its conflicts |
  | 4, a reviewer's | reviews each change at its head, and holds it until it approves |
  | 5, the goal's agent's | designs a goal's draft, cuts it into changes, and answers what they ask |
  | 9, the status agent's | writes your brief at the top of Home, up to four points on what landed and what waits, and groups the work by purpose (`../../domain/forge/status-agent.md`, 1) |
  | 10, a trial's | answers one word, so that a new model is known to run |
  | 11, Ask temper's | explains how work runs here, and proposes changes to it |
  | 17, the chat's | works with you on the code in a copy of its own, and offers what you make through the project's exits |

  A charter a deployment adds has none, so Roles says it by its
  instructions' first sentence.
- **A project's kinds 2, 4, 5, 6 and 8 have no row in the stock:**
  each is retired, and nothing reads one (`settings-kinds.md`, 1).
- **A project's rule 1 is the stock's where its home names none**
  (`../../draft/archive/stock-ways.md`, 3.1): held in code, never stored
  and no default of any kind (`stock-settings.md`, 1). The forge holds
  it as each project's rule 1 where its home's `.temper/landing.toml`
  names no rule or the home holds none (`../../domain/landing-settings.md`,
  1.5), among the rules a merge into one of the project's repositories
  meets (`settings.md`, 3).
- **What the stock brings to every project:** charter 17, the chat's;
  jobs 5 (finish), 6 (head) and 7 (write); procedure 8, the standalone
  Save of ways; job 8, which publishes that Save; procedure 9, a
  flake's trials; and job 9, which runs one trial
  (`../../domain/worker/jobs.md`, 1; `../../domain/forge/change/written.md`, 4;
  `../../domain/finding-proofs.md`).
  Jig's `Defaults` lists them in that order as `brought`
  (jig's `domain/engine/settings-store.md`, 1). Three kinds of older
  holder may lack some of them:
  - a project's copy of policy 1 (jig's `domain/engine/settings.md`, 2),
    so its people could not start a copy chat or Save from the ways page,
    or its procedures could not delegate one of the jobs;
  - a deployment's own rules or own policy 1, kept over the stock's;
  - a goal's live work, which keeps the authority it was made with, so
    its landing would be refused the jobs it delegates and held.

  Each start of the engine brings them to all three, as jig's start
  does, with no step by hand (`../../domain/copies/README.md`, 7). The
  deployment's own rules and policy 1 gain those the build before
  didn't name. Each live project's policy gains them in its ceiling and
  in each role that delegates, appending only the missing executors in
  brought order. Empty delegations stay empty. Each live task that delegates
  gains them where everything it fits under holds them. The engine logs what the start
  brought in one line once the start has ended, beside the kept
  settings' warning (`brought charter 17, job 5 and job 6 to the
  deployment's rules, policy 1, 3 projects' policies and 12 live
  tasks`). A list at its bound takes what fits, in the stock's order,
  and drops nothing. The stock rules and policy ceilings list 28 executors;
  each funded role lists 26, including only its own role. A named
  deployment's limits and kept lists need not match these stock counts.
  For each list it left lacking one, the same line names the list and the
  executors it lacks, with the bound that stopped it (`the deployment's rules lack job 7
  at authority.executors`, `task 26449 lacks job 6 at
  tasks.executor_kinds`). It then says that once that bound is raised,
  a restart brings them to the projects' policies and live tasks named,
  while the deployment's own rules and policy 1 take them by a change of
  settings. The list goes once dev.fabrig.ai has run a build that
  brought them to its live work, as code for an older store does.

## 3. Charter tools and wake policies

- **Each charter's host families** (its `tools`, jig's
  `domain/engine/executors.md`, 1): charter 5, the goal's agent's, names
  every host family but settings and asking, the stock's agent values'
  (`stock-settings.md`, 1); charter 2, a
  coding agent's (a change's producer, repairs and resolutions, and the
  implementers a goal's agent delegates), names the read and message
  families alone, since it reads the change and CI, asks its requester,
  and delivers through smith's own `deliver`, never delegating or
  effecting; charter 4, the reviewer's,
  names the read family alone, as
  its row says (`stock-settings.md`, section 1); charter 9, the status agent’s, and charter 10, a trial’s, name none; charter 13, a standing role's, names charter 5's families, so that it starts changes of its own role's file and its charter's file, and not settings, so that it proposes none (`../../domain/agent/standing.md`, section 5); charter 11, Ask temper's, names asking and settings, and is
  declared its own tools alone (`../../domain/agent/tools.md`), so that no stock
  charter is declared the settings family's `settings` and the configuring
  form of `propose_settings`, which a charter of a deployment's own naming
  that family is. As numbers, jig's
  `ToolFamilies` bits: charter 5 1,023, every family but settings and asking;
  charter 2 514; charter 4 512; charters 9 and 10 0;
  charter 11 3,072, asking 2,048 and settings 1,024; charter 13 2,047,
  charter 5's and settings'. A charter that does not name the delegate
  family is declared none of its tools (`../../domain/agent/tools.md`), so
  charters 2, 4, 9 and 10 are declared no `goal`, `change` or
  `delegate`.
  smith's host part counts a run's brief beside its tools, so a brief
  is rendered within the room its charter leaves. At `temper-box init`'s
  agent the host part's bound is the room its endpoints leave, each a
  window of 1,048,576 and an output of 128,000, the window and output of
  every stock model but the scripted one, whose window is `gpt-6-luna`'s
  (`../setup/init.md`, 6; section 6): it
  holds the largest stock charter's non-brief host part, charter 5
  with its Report contract, instructions and all four parts,
  and the control family's plan form of `change`
  (`../../domain/agent/tools-change.md`, 1), with the authorised brief, whose task
  section holds a whole spec of jig's `standard` (`limits.md`), and its 64
  sections' titles and framing, with margin; `temper-service`'s step
  tests hold the figures. At the stock agent's 128,000-token output,
  the brief's bound, `standard`'s `root.brief.brief_bytes`, is the room
  that host part leaves, less 1,472 bytes for its 64 sections' titles
  and framing and 66 bytes spare: charter 5's text and the bound move
  together, by as many bytes, the bound the other way, and so do the
  endpoints' output and the bound, a byte of bound for each token of
  output, since the room keeps two outputs and the host takes half of
  what is left. From 48,000 to 128,000 the bound loses 80,000 bytes.
  At 128,000 it is 236,029 bytes; the largest brief fabrig's development
  has had, 200 kB (section 7), still fits whole.
  `root.journal.result_bytes` stays equal to it. The stock brief
  fits whole; cutting from its last section is the fallback.
  Each charter leaves at least 2,048 bytes
  (`../../domain/agent/tools.md`). A run is offered a family's tools
  where its charter names the family and its task's authority holds it,
  and each charter's offered host part is checked against smith's bound
  (`../../domain/agent/tools.md`).
- **The stock charters' wake policies** (jig's `domain/tasks/messages.md`,
  3): charter 5 uses the coordinator's policy, the last
  delegate's result or a failure, words and notices at once, news paced
  to 30 minutes, with questions, answers and timers, and its parts offer each of those
  kinds to the run it wakes, a task's words among them, so that no kind
  it wakes for is left unread to wake it again after the run (jig's
  `domain/tasks/messages.md`, 6). Every other stock charter uses jig's
  default: words, notices and news at once, the last delegate's result
  or a failure, questions, answers and timers. A deployment sets another
  on the charter as any of its members. Charter 13, a standing role's,
  wakes at once on words and notices, on questions, answers and timers,
  and on each delegate's result (`each`), and on news paced to 30
  minutes; its part on its work offers each of those kinds, so that a
  session begun by any of them is offered the rest
  (`../../domain/agent/standing.md`, section 2). Charters 14 to 16, the
  stock's standing roles, take charter 13's policy, its models, hosts,
  run and tools, so that they differ by their instructions alone; the
  rules' and policy 1's delegation reach them as they reach charter 13.
  Under every policy, a delegate's raised result wakes its requester at
  once (jig's `domain/tasks/messages.md`, 3), so charter 5's coordinator
  hears a change that raised lines even when it is its last.
- **What the stock's words do with `raised`** (`../../domain/agent/charter.md`,
  3): charter 2 leaves documents to the project's convention, the
  design's decisions staying the designer's: it edits a document where
  its spec or the project's guide has it do so, and gives in `raised`,
  one line each naming the document and section, each place where what
  it built departs from the design or its spec and each sentence it
  found false in a document it read, leaving it out when there is none.
  Charter 5's coordinator reads every raised result and, for each line,
  fixes the design, records the departure as the project keeps design,
  or amends what follows, noting each as handled in its report note; its
  designer marks no change `wake` for that alone. Charter 5 runs nothing
  itself: its `deliver` runs the project's `deliver` check where the
  project has one, and it fixes what the check refuses and delivers
  again (`../../domain/agent/tools.md`, 4). A goal running when these
  words land keeps the charter it started with, its settings revision's
  (jig's `domain/engine/settings.md`, 3).
- **Charter 17, the chat's** (`../../domain/copies/README.md`, 4), named
  `chat`, takes charter 2's hosts and tools, its `shell` included,
  wherever they are read, and keeps its own models (8) and host
  families: jig's capability link from charter 2 to 17 leaves the
  target's models and host families its own (the user, 2026-12-14). The stock implementer enables
  `shell`, so a stock chat can run commands in its copy without a
  settings edit. A deployment can disable it for both with a `shell =
  false` overlay on charter 2, or override it for chat alone on charter
  17. Its host families are 534: charter 2's read and message, and
  control and propose, so that it steers its milestones' goals
  (`../../domain/milestones.md`, 5), each declared where its authority
  holds it, its `decided` keeping its `answers` form
  (`../../domain/copies/following.md`, 4); shell access is a workspace
  grant, not a host family.
  Its own are its instructions (`../../domain/copies/README.md`, 4), a
  waiting time of none, so that each reply parks at once, a run of no
  turn or time bound, none in each (the user's request of 2026-12-05:
  "I think it's better to put no limit by default, at least for chats,
  as Claude and Codex"; `jig/docs/design/domain/hosts/charters.md`, 3),
  so that it runs until the agent finishes or its person stops it, its
  spend bounded by the chat's budget, with a reserve of 1 turn and
  300 s that applies only at its host's own ceiling, a run that
  resumes, and jig's default wake policy, which wakes it on its person's
  words. A deployment may bound its run with turns or time of its own.
  New chats take the newest settings. A restart that brings a new
  default does not change an existing chat's settings revision; its next
  run moves to the newest if it can, as any conversation does (jig's
  `domain/engine/settings-store.md`, 1; `domain/engine/settings.md`, 4).
- **Charter 17's name:** `chat`, the name the stock `[chat]` runs by
  (`../way-file.md`, 8), and template 1's executor (`stock-settings.md`,
  1); charter 1, `delegating-chat`, is retired (`stock-settings.md`, 1,
  *Retired*). `charter copy chat` writes charter 17's words, and a
  project's `.temper/charters/chat.md` is the chat's
  (`../../domain/copies/README.md`, 4).
- **Where the charters find `under`'s items:** the brief's "What may be
  decided for your person" (`../../domain/forge/attention.md`, 5, *The
  items a run may name*), not `.temper/ways.toml`, which a project on
  the stock table or work of a stock way doesn't write them in. The
  chat's (`chat.md`) asks for "`under` where an item listed for that
  question under “What may be decided for your person” in your brief
  covers it", and the goal's agent's (`goal.md`) for "`under` where an
  item your brief lists under "What may be decided for your person"
  covers it", each in place of its words naming `.temper/ways.toml`.
  Charter 5's text and the brief's bound move together, as above.

## 4. Ask temper and its template

- **Ask temper is a setting** like any other: template 5 starts it, from
  `chat start --template 5` (`../../client/ctl/tools-acts.md`, 1) and from the
  client's Ask temper, in the rail and the tab bar, which To begin's
  first step opens (`../../client/pages/home-to-begin.md`, 1; `../../client/view-navigation.md`, 1), charter 11 runs it
  (`../../domain/agent/ask-temper.md`), and an owner may change or remove it as
  any template. Its runs read and propose settings; they never change
  one, since jig's `settings` family proposes and an owner accepts
  (jig's `domain/engine/settings-proposals.md`, 1).
- **No stock template has a value of kind 11** (`settings-kinds.md`, 1):
  template 4's, its only one, retired with it (`stock-settings.md`, 1,
  *Retired*).

## 5. Budgets and accounting

- **Built at each start** by `temper-service`'s `stock` module, as
  typed values, the instructions held in the binary, charters 5 and
  2's compiled in from `temper/crates/temper-engine-service-stock/charters/` and assembled by
  `temper-charter-set` (`../../domain/agent/charter.md`, 1). Those
  files are code to every gate: compiled in and read by tests, a change
  to them lands through a goal like code, never by hand as
  documentation, Markdown though they are, and they name no model, no
  program and no project's paths (`../../draft/stock-charters.md`, 3),
  `.goal/` being temper's own path, not a project's
  (`../../draft/any-project.md`, 4.2); `Service` passes
  jig's kinds' defaults, with the three kinds' declarations (number,
  scope, the forge's connector, the bounds above), to jig's builder in
  place of the document's members, and temper's kinds' defaults (kind
  3's) to the forge (jig's
  `domain/engine/settings-application.md`, 1), and
  makes the engine as today. A test world builds the service with
  defaults of its own in that field's place, the settings its stories
  need, so that a story not about settings makes no change to reach
  them; the binary always passes the stock.
- **Budgets in runs of the costliest model.** The stock computes C at
  each start: one worst-case completion of the costliest stock model
  among the defaults, in the deployment's units, as jig prices it
  for a run's admission (its window and output at its costliest
  prices). The calculation includes retired rows kept for old settings
  and tasks, so a change of offers does not itself cut the budget.
  The retired Fable 5.1 row gives C = 19,508: its window at its cache
  write's price and 128,000 tokens at its output price. So K is 78,032
  and a chat's 24K 1,872,768. A run is admitted only with two of them free (its reserve,
  reserve turns 1 + 1), so its allowance is K = 4C: its admission and
  room for its working turns; and at least four units for each of a
  charter's run turns (256 for the chat's 64), so that where C is small
  and prices coarse, smith's one-unit floor per completion still leaves
  a run its turns. A delegate is given half of what its
  parent has left (`../../domain/agent/tools-change.md`, 1, for `change`; a goal
  likewise), so the stock sizes for the work it is used for: a change 5K, its six tasks (a producer, a review, two
  repairs and their reviews) run one after another, each returning what
  it leaves, so that a change whose runs each spent a whole K would be
  held for its budget at its sixth, naming it (`../../domain/forge/change/repairs.md`
  ), and funded by a release or `temper ctl project fund`; an advisor K; a coordinator 11K, its own run and a change; a
  chat 24K, its run, an advisor and two coordinators; the ceilings and
  the owner's and a maintainer's pools 80 × 24K, 1,920K, so that eighty chats or goals, each
  taking a chat's 24K as allowed, are funded at once from the owner's
  pool, five times the fourteen fabrig's development has had at once. The
  project's period and the rules' period spend are one chat's more, 81 × 24K,
  1,944K. A pool reserves its whole budget from the period when it opens, and
  what the deployment itself starts draws on what no pool reserved
  (`../../domain/forge/status-agent.md`, 1), so that 24K stands outside the pools, and what
  a person may spend is the same as without it. A deployment whose models change
  between starts gets new defaults, a release's revision (`settings.md`, 5, step 1).
- **Budgets off at first.** temper gives jig's core budgets off for a
  fresh store (jig's `domain/authority-budgets.md`, 2), so a new
  deployment judges no spend, neither jig's checks nor temper's own (a
  start's or a goal's share no more than a run's minimum, a finding's
  repair or a follow's change beyond what is left, a change's step held
  for spend below a run's reserve: `../../domain/agent/tools-change.md`,
  1; `../../domain/forge/change/repairs-releases.md`): the figures above are given, reserved and
  charged all the same, each run spends at most the rules' cap, K, and
  pages show no budget (`../../client/pages/shared-behaviour.md`, 1,
  *Budgets off*). A store from before keeps budgets on, as jig's row
  reads it, until an owner turns them off. `temper ctl deployment
  budgets on|off` is the switch's one surface
  (`../../client/ctl/tools-acts.md`, 1): no settings file, proposal or
  page names it.
- **A fine unit.** smith charges each completion at least one whole
  unit, so `temper-box init` states its models' prices in thousandths of a
  dollar per 1,000,000 tokens, that floor costing a run nothing it
  needs; C, and so every budget above, scales with it.

## 6. Models and prices

- **The stock catalogue** offers six models, three per provider. Their
  prices are in thousandths of a dollar per million tokens. Fable 5.2's
  and GPT-6.2 Astra's standard prices were read on 2026-12-07 from
  [Anthropic's pricing](https://platform.claude.com/docs/en/about-claude/pricing)
  and [OpenAI's pricing](https://developers.openai.com/api/docs/pricing).
  The GPT-6.2 prices are for short context and 30-minute cache writes;
  Terra is priced for cached input as for input. Each model takes efforts
  `low`, `medium`, `high`, `xhigh` and `max`; Terra also takes `none`.
  The window is 1,048,576 and output 128,000. The five-minute cache life
  (`cache_life_ms` 300,000) lets a standing role resume within it
  (jig's `domain/tasks/standing.md`, 5.3).

  | Number | `name` | `shown` | Provider | `effort` | Input, output | Cached, cache write |
  |---|---|---|---|---|---|---|
  | 1 | `claude-opus-5-5` | Opus 5.5 | Anthropic | `high` | 4,000, 20,000 | 200, 5,000 |
  | 2 | `claude-sonnet-5-5` | Sonnet 5.5 | Anthropic | `high` | 2,000, 10,000 | 200, 2,500 |
  | 6 | `gpt-6.1-terra` | GPT-6.1 Terra | OpenAI | `medium` | 1,000, 5,000 | as input, none |
  | 9 | `gpt-6.2-sol` | GPT-6.2 Sol | OpenAI | `high` | 2,000, 10,000 | 100, 2,500 |
  | 10 | `claude-fable-5-2` | Fable 5.2 | Anthropic | `high` | 8,000, 40,000 | 200, 10,000 |
  | 11 | `gpt-6.2-astra` | GPT-6.2 Astra | OpenAI | `high` | 8,000, 40,000 | 400, 10,000 |

  Numbers 3 (`claude-fable-5-1`), 4 (`gpt-6.1-sol`), 5 (`gpt-6-astra`)
  and 7 (`gpt-6-luna`) stay with their names for stored references, but
  their defaults are withdrawn and not offered to new work. A model a
  deployment changed stays as it left it (8). Provider discovery and a
  deployment's own model settings still work as before. Number 8 is the
  box's scripted model, with the same window, output 8,192, its own prices
  and no cache life (`../setup/init.md`, 6; `providers.md`, 4).
- **Two stock models declare faster speeds** (jig's
  `domain/engine/settings-catalogue.md`, 1), at their providers' prices
  for them, in the same unit, read on 2026-11-21 and 2026-11-27
  (`../../draft/archive/model-speeds.md`, section 2):

  | Model | Speed | Input, output | Cached, cache write |
  |---|---|---|---|
  | `gpt-6.2-sol` | `fast`, also `priority` | 4,000, 20,000 | 200, 5,000 |
  | `gpt-6.2-sol` | `ultrafast` | 12,000, 60,000 | 600, 15,000 |
  | `claude-opus-5-5` | `fast` | 8,000, 40,000 | 400, 10,000 |

  Ultrafast is six times standard, its list price from 2027-03-01, the
  user's figure of 2026-11-27: until then it overcounts by half, so a
  budget stops early rather than late, and nothing held needs repricing
  on that date. No stock model, charter or template defaults to a faster
  speed. Fable 5.2 and GPT-6.2 Astra declare standard pricing alone in the
  stock. A deployment can declare other speeds by a set.
- **Claude's cache prices are Anthropic's:** a cache read $0.20 per
  million tokens and a cache write 1.25 times the input price, for the
  five-minute cache smith's marks ask for (skein's `llm/wire.md`, 1.7),
  since Anthropic's page gives them and a key pays them. They are the same
  whichever way a run reaches Claude, Claude Code's program or a key:
  a subscription's runs bill nobody, but their spend is counted at the
  same prices, so that a project's budget means the same either way
  (`../../draft/claude-api.md`, section 5). jig prices a completion's
  worst case at the dearest of its input kinds' prices, so Claude's cache
  write raises C (Budgets in runs of the costliest model, above).
- **The stock's output is the models' 128,000.** Every stock model
  declares the largest reply its model allows, unless temper needs less,
  and then the largest temper allows (the user, 2026-12-02). Each of the
  eight allows 128,000: OpenAI's model pages for GPT-6.2 Sol, GPT-6.1
  Sol, GPT-6 Astra, GPT-6.1 Terra and GPT-6 Luna, read on 2026-12-02
  ("128,000 max output tokens"), and Anthropic's for Opus 5.5, Sonnet 5.5
  and Fable 5.1 (smith's `shell/settings.md`). temper's stock agent
  declares that output on every endpoint (`derived.md`, section 3;
  `settings-output.md`, 1), its own limit lifted from 48,000 (the user,
  2026-12-02), so each of the eight declares 128,000, and the scripted
  model keeps its own. On the direct route Claude's output bounds
  thinking and the answer together, since `max_tokens` is the declared
  output (skein's `llm/wire.md`, 1.7), as OpenAI's reasoning models'
  output already does. It raises every run's worst-case completion, and
  so C and every budget that follows it (Budgets in runs of the costliest
  model, above): from 48,000, C moves from 15,508 to 19,508 and K from
  62,032 to 78,032. smith derives the host part and the agent's largest
  turn from the agent's endpoints (smith's
  `protocol/limits-derivation.md`, 1.6 and 1.9), whose output each stock
  model declares, so a stock model's room is the agent's room exactly,
  which smith's admission of a charter's models takes
  (`../../domain/agent/charter.md`, 5). Each output a window reserves
  takes its tokens from the room, so the host part is 80,000 bytes
  smaller than at 48,000, and the brief's bound with it (section 3), and
  the agent's largest turn grows (`derived.md`, section 3).

## 7. Limits and floors

- **The box's limits for that work.** `temper-box init`'s document, and
  `temper/crates/temper-service-core/owned.json`, name the `standard` profiles, jig's and
  temper's (`limits.md`; jig's `protocol/limits.md`),
  sized for a project of fabrig's scale: its own development,
  measured over three days (1,834 Codex runs and 636 Claude
  calls), with five times the largest figure seen, rounded up, so that
  a fresh box runs such a project with no override (the user's
  decision, 2026-11-03):

  | What | Largest seen (median) | The default |
  |---|---|---|
  | tasks in one goal's tree, over its life | 73 (2) | `tasks.tree_tasks` 384; the stock's delegation 384 |
  | depth of the work tree | 5 | `tasks.depth` 32; the stock's delegation 32 deep |
  | tasks made in one atomic creation (a plan's tasks at once) | 30 | `tasks.batch` 160 |
  | live tasks in a deployment | 25 (3) | `tasks.tasks` and `tasks.project_tasks` 128 |
  | live tasks under one goal | 15 | 80, within the project's 128 |
  | live goals at once | 14 | `tasks.project_goals` 80 |
  | live direct delegates of one task | 15 | `tasks.delegates` 80, `people.operations` 81 |
  | questions per change or task | 15 (1) | `forge.change_policy.questions` 80; a task's inbox, `tasks.inbox_messages` 82 |
  | runs per task (repairs, retries) | 14 (1) | a change's `repairs`, `resolutions`, `updates` and `tasks` 80 |
  | turns in one run | 156 (37) | the stock's 800; the agent's `max_turns` 800 |
  | one run's wall time | 76 minutes (8) | the stock's 8 hours |
  | tool calls in one model response | 9 (1) | the agent's `calls_per_response` 48 |
  | sub-agents at once in one run | 5 | the agent's `conversations` 26, a run and 25 |
  | a task's spec, a message | 19 kB (5.9 kB) | `tasks.spec_bytes` 131,072; `tasks.message_bytes` 262,144 in the profile, since a result is a message in its parent's inbox; the box's, what its agent takes (below) |
  | a report (a result) | 46 kB (4.9 kB) | `tasks.result_bytes` 262,144 in the profile; the box's, its message bound; templates 1 and 2's report, the deployment's result bound |
  | a run's brief | 200 kB (55 kB) | what the host part leaves at `temper-box init`'s models (`../../domain/agent/room.md`, 1) |
  | chats or goals funded at once from one owner's pool | 14 | 80 (the budgets, above) |
  | live changes in a project | 18 | `forge.changes` 128, `forge.holds` and `forge.tasks` 128 |
  | conflicted paths in one merge | past 4, the bound then, on a goal's merge (2026-11-11) | `checkout.conflicts` 512 and `git_component.stdout_bytes` 131,072 in both profiles, for a merge of a few hundred conflicted paths (`limits.md`, the checkout's capacity) |

  The stock's counts that dev.fabrig.ai's documents override are sized
  at twice its figures where those run above this table's defaults
  (`limits.md`, sized from what), and the stock's carriers are derived
  (`derived.md`). The table's defaults hold elsewhere.

  The stock and the reference's whole delegation (`reference.md`) fit the
  settings form's receiving bound. The reference omits charter 13, so its
  ceilings list 24 executors and its owner lists 22.
  A limit the table does not name moves with the ones it is coupled to
  (a store row, a carrier, an inbox), sized the same way or the least
  the start's checks take. jig's and temper's stored formats changed in
  place for these figures, before the first release (jig's
  `protocol/store/records.md`, 1 and 3). The document's overrides say only
  what differs from the profiles: temper's client's documents
  (`documents.rows` 2, `documents.text_bytes` 512; `../setup/init.md`, 4), the agent's carriers
  (`settings-output.md`, 1; `../setup/init.md`, 4) with the bounds that follow its message
  (`../setup/init.md`, 4), the forge's repositories and output (`../setup/init.md`,
  6); and, at what the box had, the
  clients' streams, `clients.streams` and `clients_http.streams` 8,
  each with four ordinary exchanges beside it in what carries it
  (`clients.exchanges`, `clients_http.calls` and temper's server
  connections, 12), since every `temper ctl` call holds a stream and a
  wait holds it for the wait, so a person and a walk hold three to five
  at once, and the engine's watch rooms follow them (`limits.md`). One call's arguments are bounded by its model's output, not
  by the message bound: the agent's `tool_payload`, and
  `checkout.message_bytes` with it, is the largest smith admits at
  init's models (`settings-output.md`, 1). smith offers a run a message within the same
  payload, two bytes less for its separator, and the fleet holds a
  host's agent to the engine's message bound at its hello (jig's
  `protocol/limits.md`), so the box's `tasks.message_bytes`
  and `tasks.result_bytes` are its agent's message, the payload less
  two, overridden below the profile's 262,144: a report or message of
  the table's size reaches a run only from a model whose output admits
  that payload (`settings-output.md`, 1).
- **The box's concurrency** comes from its `local` setting, not a
  document override (`figures.md`, section 4). Its 12 places by default
  size the worker's slots, `checkout.workspaces` and
  `git_component.operations` alike.
- **The stock sets floors under the limits.** Its own values must fit
  the limits they are checked against: a configuration whose
  `core.policy_bytes` is below policy 1's encoding, or whose
  `authority.grants` is below the rules' grants, is refused at the
  start, naming the limit and the stock setting. Policy 1's complete
  snapshot is 6,679 bytes, below `standard`'s 16,384-byte
  `core.policy_bytes`. The rules and policy ceilings name 28 executors,
  which sets both the `authority.executors` and `tasks.executor_kinds`
  floors. `standard`, as used by init, holds 64 executor kinds at each
  limit and 48 charters in `tasks.charters`. A seeded project uses those
  same bounds; it needs no policy-byte override or wider store codec.
  The `core.run_bytes`
  floor measures the resolved charter, including its parts and catalogue
  models; charter 5 sets it at init's catalogue, its four files and its
  models', which `temper-service`'s floor test holds exactly. The root holds a run's charter within
  `root.journal.run_bytes`, 65,536 in both of temper's profiles, the
  reference room's (`reference.md`), so that a fresh box admits the
  stock and an overlay of a few KB over it
  (`../../draft/stock-charters.md`, 3); the larger charter 5 leaves its
  brief less of the host part, and `standard`'s
  `root.brief.brief_bytes` follows that room by the rule above. A start's
  problem about a stock setting names it as ctl does, `charter 2.hosts`.

## 8. Model selection and releases

- **The stock charters' models are their first choices and the rest:** a
  stock charter names its first choices, those among the defaults, then
  "the rest", so that a model the catalogue gains needs no charter's change
  (jig's `domain/engine/settings-catalogue.md`, 1). A task
  given no LLM choice takes the first with an account usable now, at
  the effort its charter gives that model, else the model's default
  (jig's `domain/accounts-uses.md`, 1.3):

  | Charter | First choices, in order | Later | Then |
  |---|---|---|---|
  | charter 5 (goal) | `claude-opus-5-5`, `gpt-6.2-astra`, `gpt-6.2-sol` | `claude-opus-5-5`, `gpt-6.2-astra` | the rest |
  | charter 11 (Ask temper) | `claude-opus-5-5`, `gpt-6.2-astra`, `gpt-6.2-sol` | none | the rest |
  | charters 2 (implementer) and 4 (reviewer) | `gpt-6.2-sol`, `claude-sonnet-5-5` | none | the rest |
  | every other stock charter, the chat's among them | `claude-opus-5-5`, `gpt-6.2-sol` | none | the rest |

  Charter 5 gives Opus 5.5 and GPT-6.2 Astra `xhigh` where the
  catalogue's model takes it, Astra `high` otherwise, and Astra the
  `standard` speed; every other first choice takes its model's default
  (the user, 2026-12-14). So on a ChatGPT plan alone the goal agent
  uses GPT-6.2 Astra at `xhigh`, including for goals in Milestone, Ask
  temper also prefers Astra to Sol, and chats, implementers and
  reviewers use GPT-6.2 Sol. On Claude alone, Opus 5.5 is first for
  the goal agent, Ask temper and chats, and Sonnet 5.5 for
  implementers and reviewers. A catalogue holding none of a charter's first
  choices starts with its lowest-numbered active model.
- **Charter 5's later phase** (`../../draft/archive/charter-models.md`, 12; jig's
  `domain/tasks/models.md`, 6), the *Later* column, is the order of every
  run of a goal after its first activation's, its coordinator's: Opus
  5.5 and GPT-6.2 Astra at `high` where the catalogue's model takes it,
  else at the model's default, each at the speed its first phase gives
  it, Astra `standard`; then the rest, as its first order takes it. A
  catalogue holding neither leaves charter 5 no `later`. No stock
  charter names `subagents`, so each run's
  sub-agents are its phase's order but its main, and only charter 5
  has a `later`; the chat's charter 17 keeps its own models, none of
  charter 2's (3). So on a Claude account alone a goal designs on Opus
  5.5 `xhigh` and coordinates on Opus 5.5 `high`, and on a ChatGPT
  account alone on Astra at `xhigh`, then `high`, the account kept
  across the phases (jig's `domain/tasks/models.md`, 7).
  A release whose models differ gives new defaults, which make a revision
  recorded as the release's (jig's `domain/engine/settings-store.md`, 1); a model a
  person changed or turned off stays as they left it.
- **A model of the catalogue** changes as any setting does: a proposal, which
  Ask temper can make, or an owner's act on Settings, Models
  (`../../client/pages/README.md`). A task keeps the model it has. A model added
  by name takes its provider's dearest stock model's figures, marked estimated
  (jig's `domain/engine/settings-catalogue.md`, 1).
- **A release's new model that a deployment already holds by name,** as
  one that added its own `gpt-6.2-sol` before this stock did, is left out at the start,
  before its checks: the deployment keeps its own model at its own
  number, and what names it goes on naming it (jig's
  `domain/engine/settings-store.md`, 1). A charter names its first
  choices by name, so there the stock charters' `gpt-6.2-sol` is the
  deployment's own, at its own number. Removing or resetting the
  deployment's own model gives the name back: the same decision brings
  the stock model in at its stock number with the binary's value, needing
  no restart, and every check of the change, a project's `.temper/` files
  and a charter's room among them, judges the settings with it present
  (jig's `domain/engine/settings-catalogue.md`, 1). So dev.fabrig.ai's own
  `gpt-6.2-sol`, model 39, gives way to stock model 9: what named 39
  names 9, and a running run keeps the model it runs with until it ends.
- **A release that changes a default** reaches every deployment that
  kept it. A setting no change is over follows the binary's default, so
  at the next start the new default makes a revision recorded as the
  release's, with no proposal (jig's `domain/engine/settings-store.md`, 1): new
  work takes it, running work keeps the revision it runs under (jig's
  `domain/engine/settings.md`, 3), and the release's notes name each default
  it changed. An overlay follows each member of its charter's default
  it doesn't name (jig's `domain/engine/overlays.md`, 1), so a
  deployment whose overlay of charter 5 replaces its `model` or
  `alternatives` and not its `later` takes the release's `later` for
  its later runs: the release's notes say so, `upgrade --check` lists
  each such overlay (`../binaries-box.md`, 2), and `"later": null` in
  the overlay keeps the charter one phase (the user, 2026-12-14). A
  setting a deployment changed keeps its change; a reset
  removes the stored change, as a change of its own, and the setting
  follows the default again. Before upgrading a deployment that pins a
  retired model, use `upgrade --check` and retarget it or explicitly keep
  that model enabled. The stock models' output of 128,000 is such a
  default (section 6): a stock model a deployment kept takes it at the
  next start; one whose output it changed keeps its change, a whole
  model's (jig's `domain/engine/settings-store.md`, 1), so dev.fabrig.ai's
  models 1 and 4, changed to 48,000, keep 48,000 until a reset; and a
  task's stored choice keeps its model, which it names by number. The
  `agents` setting's endpoints and payload are such a default too
  (`figures.md`, 5): a deployment that kept it takes 128,000 on every
  endpoint and the stock's payload at its next start, its workers at
  theirs, and one that changed it keeps its own figures
  (`derived.md`, section 2).

## 9. Open questions

- **Ask temper's real-model walk** (`stock.md`): the small chat's walk follows
  landing; the request bound covers
  temper's parts, not Claude Code's own MCP-attached overhead.

- **128,000 output tokens through a real provider** ("The stock's output
  is the models' 128,000"): no focused or fuzzy test sends a provider a
  request at that output, and the live tier runs after landing. Default:
  the providers' pages as read on 2026-12-02; a provider that refuses
  the figure fails the request, naming it, and a deployment lowers that
  model's output by a set.
