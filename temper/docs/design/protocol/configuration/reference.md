Contract: the reference's configuration, the profile a deployment applies over the stock to run the reference process, its files in `temper/crates/temper-docs/reference/` and what each holds; an owner setting up a box for the reference, the tests that read those files, and stage one's golden and judge, which cite this document as their rules' source, depend on it.

# The reference's configuration

The reference process is settings over the stock, never a stock of its
own: a deployment runs the stock until an owner applies them, and a
release that changes the stock changes nothing of them. Its charters are
overlays over the stock's that carry the reference's fields alone and no
text, so that its runs read the stock's words and a release's new stock
reaches it with the overlays in place.

## 1. Its files

The example's files live in `temper/crates/temper-docs/reference/`,
which `temper-docs` exports to the tests that read them
(`temper_docs::reference`): `settings.json`, `room.json`, `landing.json`
and their `README.md`, which gives an owner the commands, in order.

- **`settings.json`,** a settings file in the form `temper ctl settings
  apply` reads ([`file-formats.md`](file-formats.md)), applied once after
  the deployment's first start, a later edition the same way:
  - *charter 5's overlay, the goal's agent's:* the reference's model,
    `claude-opus-5-5`, with no alternatives; its documents, `AGENTS.md`'s
    "1. In one page" and skein's
    `skein/docs/foundation/programming-model.md`'s "1. In one page", on
    the home repository's `main`, each naming the forge's host, owner and
    repository the walk fills in, as the landing rules do; the stock's
    run, 800 turns and 8 hours, a reserve of 1 turn and 300 s, and the
    reference's spend, named so that a stock that changes them leaves the
    reference's; no shell. No instructions and no parts: its runs read
    the stock's charter 5;
  - *charter 2's overlay, the implementer's:* `gpt-6.2-sol`, with no
    alternatives; the same run, reserve and spend; smith's shell family.
    No text: its runs read the stock's charter 2;
  - *template 4,* "goal landed whole", its executor charter 5, a report
    of 63,738 bytes, ended by the goal's closer, and its models
    `claude-opus-5-5` at `xhigh` first and `high` later, with the same
    sub-agents at `high`;
  - *kind 1's rules 1 and 2,* the landing rules ([`settings-kinds.md`](settings-kinds.md),
    2), with the forge's host, owner and repository the walk fills in:
    main's rule (`forge`, the host, the owner, the name, `branch`,
    exactly `main`: enforced, CI passed, up to date, no gate beyond CI,
    which runs the project's full gate at a goal's landing's head) and
    the rule for goal branches (the same path to `branch`, open on
    `temper`: enforced, asking no CI, no update and no gate), and no
    rule on every branch, since rules add and such a rule's CI would
    hold every merge into a goal's branch.
- **`room.json`,** a call's room: its `agent` member, `tool_payload`
  63,740 and `output` 48,000, set on the agent and on every endpoint;
  its `worker` member, the worker's limits that follow them, merged over
  each worker. The engine's and application's carriers derive from that
  turn and payload, so `room.json` holds only the agent's and worker's
  figures. The reference is a deployment that declares a smaller output
  than the stock's and keeps it.
- **`landing.json`,** project 1's landing, `flakes` `none`, since its
  checks run only tests that replay, and its repository's tiers: no gate,
  and two tiers, main's `slow`, the slow suites, workflow
  `tier-slow.yml`; and the goal branch's `goal`, the gate without its
  slowest suites, workflow `tier-goal.yml`, `span_ms` 1,200,000; each
  uploading its failing tests as `failing`, one id per line. Its items
  are of the retired kinds 4 and 5, so a deployment refuses them: the
  case's home carries the same in its `.temper/landing.toml` and
  `.temper/ci.toml`.

## 2. Applying the profile

- **The limits** are `limits` and `temper-limits` settings over the
  stock ([`limit-settings.md`](limit-settings.md)), confirmed through
  ctl, never in a configuration file; in-process checks give the same
  figures to the start typed, through
  `temper-limits-fixtures::reference_over`. They size one goal of a
  hundred changes and bound each change's questions to four; no budget
  or time moves:

  | Limit | The stock | The reference | For |
  |---|---|---|---|
  | `tasks.tree_tasks` | 384 | 1,024 | a goal's tree over its life: about a hundred changes of about eight tasks each, the goal and its person tasks |
  | `forge.change_policy.questions` | 80 | 4 | questions per change |

  `root.journal.run_bytes`, 65,536, is the stock's own bound, which
  admits the charters its overlays make over the stock.
- **The agents' figures:** at the stock's first start, before any work,
  an owner applies the `agents` setting with `declared.tool_payload` at
  `room.json`'s `agent.tool_payload` and each endpoint's and the
  fallback's `output` at `agent.output`, its other figures kept.
- **The rules and policy 1** are widened from their current values,
  which hold the deployment's own budgets, read with `temper ctl
  settings show --json` and applied whole: the tools, notes and
  delegation kinds the reference's charters need, each kept once, the
  standing role's charter taken out, every other field and granted bit
  kept. Policy 1 reaches projects made after it; an existing project
  takes the same widening as a `project-policy` item.
- **The case's landing rule** is its home's: rule 1 in
  `.temper/landing.toml`, main's rule naming a branch (`branch`, exactly
  `main`), landed as any change of the home, in place of the stock's
  rule 1 over every branch, whose CI and up-to-date requirements would
  hold merges into goal branches.
- **The repository** carries its merge style, its hooks
  (`.temper/hooks/deliver`, which `finish` links to, `merge` and
  `close`) and its tiers' workflows, `tier-slow.yml` and
  `tier-goal.yml`, dispatch-only, each running the ids in its
  `temper_tests` input alone when given them.

## 3. What the reference's runs rely on

- **The stock's words, not the reference's:** the reference keeps no
  text of its own. The stock's charter 5 designs and cuts its goal
  itself, answers what its changes ask with questions `up`, triages a
  red of its goal's tier, makes no catch-up changes when main moves
  under its goal, and makes no close-out, landing or finish once its
  plan's changes end: its goal's closer settles status, lands the goal
  and writes the goal's report. The stock's charter 2 checks its spec
  before it asks and reports what it leaves under Left.
- **A charter's turns, time and run spend** must fit the bounds a worker
  advertises, or no host takes its tasks: journal room alone does not
  make a worker eligible to run it.
- **Coding agents run no build or test:** the repository's delivery
  check runs them at each delivery. A pull request into a goal's branch
  runs no CI, so a delivery's checks are the only checks a change meets
  before it lands there; the landing's CI into main is the guard. An
  agent can change what a check runs: it is no security boundary.

## 4. Checked as it is read

- A test decodes `settings.json` as `temper ctl settings apply` decodes
  one, so an edition that no longer reads is red before a walk meets
  it.
- A test merges `room.json`'s worker figures over `temper-box init`'s
  and gives the reference's limits to the start typed, running its
  checks with the agent `room.json` sets, holds its figures to the
  carriers that agent derives, and holds the settings file to them,
  applied over the stock: the charters its overlays make within
  `tasks.charters`, their documents within `tasks.charter_documents`,
  their turns within the agent's `max_turns`, their turns, time and run
  spend within the bounds a stock worker advertises, and the stored
  policy, its parts with it, within `root.journal.run_bytes`. The tests
  read the charter a run receives, the stock's words under the
  reference's fields, never an item's text.
