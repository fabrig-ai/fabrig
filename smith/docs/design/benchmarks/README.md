# Benchmarks

## Purpose

How smith shows that a change has the effect it claims and keeps it while
providers, models and other agents change under it, and how smith
compares with other agents. Benchmarks run the product against real
providers; they find and show, while tests specify and gate. They serve
smith's developers, a fix's commit body and the parity verdict. They are
never the merge gate, nor a ranking.

## Ideas

- **A task** is a prompt, byte-identical for every agent, a seed, a model
  tier, budgets, checks and the smith packages it guards. **An attempt**
  is one run of a task by one agent configuration in a fresh workspace,
  ending in one result.
- **Kinds,** a closed set: a **probe** forces one behaviour and passes or
  fails; a **fixture** is a small coding task with a hidden grader, for
  trends and comparisons; a **repository task** is a real repository at a
  frozen commit with every dependency vendored, run rarely.
- **Checks:** outcome checks, agent-neutral, read once the agent's tree
  has ended; event checks, read from smith's event stream; passive
  checks, run on every attempt. A task names the checks that decide it.
- **Whose failure:** a failed deciding check is the model's when it
  judges what the prompt asks of the model, smith's when it judges
  smith's contracts. A check whose condition never arose is "not
  exercised", neither pass nor fail.
- **Calibration:** a probe gates nothing until it has passed ten times
  within twelve attempts on the binary it guards and failed before the
  fix or on a control; its block stands while its prompt, seed and checks
  keep their digests.
- **An arm** is a binary, a configuration override or an agent; two make
  a fix, a control, a decision or a comparison. A suite is what a run
  runs: tasks, agent configurations, tier, design, repetitions, budgets.
- **Agents are adapters:** smith, Codex and Claude Code, a closed set,
  each prepared, commanded, observed, collected and classified by a
  module of its own, run as it ships at a pinned version.
- **Tiers:** a task names a model tier, small or working, never a model;
  `agents/models.toml` maps each tier and provider to a model and effort.
- **Measures:** every measurement is observed, a lower bound, or
  unavailable with its reason; tokens count once per response; spend is
  priced as billed, each response at the rates its own prompt reaches.
- **Parity:** non-inferiority to Codex on outcome, time and cost, the
  verdict of one run of its own suite, recomputed offline by one command.

## Invariants

- No gate check runs an agent; only the offline tier is a test, and it
  runs in the focused suite with no agent and no network.
- Unknown is never zero, and is never filled from another scope.
- Results of different task versions, faces or result versions are never
  compared; a baseline is retaken, never read across versions.
- An attempt ends when its whole process tree has ended; the hard
  deadline terminates, then kills, the tree.
- Nothing the harness runs reads or writes a person's own tool
  directories; each agent runs on a login of the harness's own.
- Every grader fails on the seed and passes on the task's reference.
- A fix names the probe that guards it, failing before and passing after,
  in its commit body; a fix with no probe adds one, calibrated. An
  improvement shown on fixtures names a `compare` run of its parent and
  the change, interleaved, instead; a change in a parity series, a
  `parity-change` run or the counts it targets.
- Raw results stay outside the tree; summaries and baselines are
  committed, and a verdict recomputes from its summary.

## Edges

- **Reads:** smith's event stream through `smith-events`, so a changed
  record fails the build or the offline tier, never a run
  ([protocol](../protocol/README.md)); smith's commands, settings,
  presets, price list and exit codes ([shell](../shell/README.md));
  smith's run, budget and tool contracts, which probes force
  ([domain](../domain/README.md)); skein's world harness and process
  supervision; Codex's JSON lines and rollouts, Claude Code's stream.
- **Read by:** smith's developers and commit bodies; the live tier, which
  runs smith the same way on logins of its own ([smith](../README.md));
  the repository step, which checks that every guard names a package.
- **Leans on skein:** what the harness needs that is generic to
  processes, such as a tree's settlement and accounting, lands in skein
  first. The harness is no world: no schedule, replay or referee of its
  own.

## Decisions

- Benchmarks are not tests: a finding is reproduced in the lowest tier
  that shows it ([testing strategy](../../../../skein/docs/foundation/testing-strategy.md));
  the probe stays as evidence.
- smith is driven only as it ships, `smith exec --json` or `smith --trace`
  at a pseudo-terminal; no adapter face for an older binary is kept.
- Codex's threads come from its rollouts alone, never its state
  database: each rollout's opening names its thread and parent, so no
  SQLite is linked.
- A comparison's pin changes only what an attempt must own: paths, model
  and effort, account, and the keys that keep it unattended and
  isolated; restating a default was turned down.
- Comparisons interleave arms in one session and report a median ratio
  with a bootstrap interval against the task's minimum detectable effect;
  "none detected" is never "equal".
- The repository kind claims only large effects, disjoint ranges, since
  three attempts reach no significance.
- A failed parity verdict is answered by a change naming its cause, never
  by another run of the same smith.
- Arms build in the harness's own clone with Cargo's dev profile, one
  build at a time; live commands never compile.
- The harness is ordinary Rust under skein's test-harness rules
  ([programming model](../../../../skein/docs/foundation/programming-model.md)):
  orders and samples draw from a recorded seed, time from one monotonic
  clock; its own `clippy.toml` allows starting processes.
- smith's crate directory comes from `CARGO_MANIFEST_DIR` at run time and
  the smith tree from `--repository`; no path is compiled in.
- Linux-only tests are gated by `cfg(target_os = "linux")` with the reason
  beside them; the harness's live commands stay Linux's, and macOS runs
  its tests alone.

## In the code

- `smith-bench` (`smith/benchmarks`): the binary and library; `Task`,
  `Suite`, `Agent`, `Provider`, `Request`, `Measure`, `Judgment`.
- Modules by concern: `agent` (one module per agent), `run` and `process`
  (attempts and supervision), `probe` (calibration, gating), `grade`,
  `passive`, `tokens`, `stats`, `summary`, `parity`, `credential`,
  `isolate`, `bundle`.
- Data: `tasks/<kind>/<id>/`, `suites/`, `agents/` (pins,
  `models.toml`, smith's `accounts.toml`), `baselines/`, `summaries/`;
  how to run it is `smith/benchmarks/README.md`.
- Tests: `tests/step` and `tests/suite` with recorded outputs in
  `tests/recorded`; `smith-bench-fixtures` (`smith/testing`) for laid
  trees, requests and parity summaries.

## Contracts

- [`tasks.md`](tasks.md): the task, suite and pin forms authors write and
  `check` reads, and how a task is judged.
- [`results.md`](results.md): the result, its tokens and ends, and the
  statistics summaries and baselines hold.
- [`isolation.md`](isolation.md): the harness's logins, credentials and
  what keeps an attempt apart.
- [`codex-parity.md`](codex-parity.md): the parity verdict, its criteria
  and margins, and the `parity` command.

## Open questions

- What was asked and isn't built, and the questions awaiting the user:
  [`unbuilt.md`](unbuilt.md).
- The harness names the OpenAI provider `codex`, where smith's presets
  name it `openai`.
