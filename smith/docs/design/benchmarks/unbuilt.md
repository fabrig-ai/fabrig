# Benchmarks: unbuilt

What smith's benchmarks design (its README and status file), the catalogue (catalogue.md), the agent adapters (agents.md), parity with Codex (codex-parity.md), isolation (isolation.md) and results (results.md), with their status files, asked for and the code hasn't built. One line each; the map is [`README.md`](README.md).

## Tasks and suites

- Calibrate every probe: `budget` and its variants, `cache-reuse`, `credentials`, `failures`, `follow-up`, `large-write`, `parallel-children`, `parallel-read`, `paths`, `slow-completion`, `smoke-tools`, `first-request/headless`, and `tool-output` with its `timeout` variant hold no calibration block, so they gate nothing, the `smoke` suite's among them (catalogue.md; README; their status files).
- A `cache-reuse/idle-gap` variant, a message after a gap past the cache's lifetime, run weekly (catalogue.md; its status).
- The `probes` suite lists every probe and variant, `budget/spend` included (catalogue.md; its status).
- The `mid-work` probe: a message offered between completions of long work, and threshold notes the same way (catalogue.md).
- The `build-environment` probe: a seed with an ambient build wrapper that builds and tests, for trees that declare build profiles (catalogue.md).
- The `affinity` experiment over `cache-reuse`: the cache key and session header, plus the thread header, plus private routing state and reasoning context, adopted only on a material gain (catalogue.md).
- The `cache-lifetime` experiment over `cache-reuse/idle-gap`: Anthropic's default cache lifetime against a longer one (catalogue.md).
- The `delegation` experiment over `shell-cwd`: each agent with its sub-agents off, and both with them on (catalogue.md).
- The `edit-format` experiment over `03-planner` ("add a doc comment to each public function and run the tests"): each dialect's formats, by completions before the first edit and edits that fail (catalogue.md).
- `shell-cwd` at version 3 validated on its bundle: `smith-bench validate repository/shell-cwd` on a machine holding it, showing that the first grade finds the frozen workspace's two source lines, that the grade keeps its 80 s, that the oracle compiles against the frozen tree, and that the seed fails and the reference passes (catalogue.md's status).

## Agents and providers

- The Claude Code arm: the adapter runs `claude -p` with a configuration directory of the harness's, its own settings, instructions and empty MCP configuration by flags, observes its stream and classifies its result; `smith-bench` refuses the agent today (agents.md; its status).
- An `anthropic` working tier in `agents/models.toml`, and smith run on both providers in the `probes` suite (agents.md; catalogue.md; their status files).
- A suite that runs the `smith-claude-code` arm (agents.md's status).
- Claude Code on the outcome halves of the `probes` suite and as an agent of the `compare` suite (catalogue.md).

## Parity and results

- Parity shown on `shell-cwd` at version 3: the parity baselines and every committed summary hold it at version 2, so a run's drift asks for a baseline to be retaken (codex-parity.md's status).
- A `parity-change` projection on the change's own ratio alone, the baseline's statistic times that ratio; the code also multiplies in the ratio of each landed change named by `--landed`, which counts each landed change twice, as a change and as the next one's parent (codex-parity.md; its status).
- Raw results scanned for credentials before they leave the machine (README).

## Questions

- Question: whether a Codex version after 0.160.0 still writes each thread's rollout under `sessions/` or `archived_sessions/` with its own `session_meta` first, still links each child to its parent in that opening record before the child's first response, and still trusts the attempt root by `projects.<root>.trust_level`; a new pin checks each on a recorded attempt with a child and a grandchild before its first comparison (README).
- Question: which Claude Code settings allow edits and commands headless; whether `CLAUDE_CONFIG_DIR` keeps every user file out; whether `claude-haiku-5-5` runs at low effort on a subscription (README).
- Question: whether Claude Code attempts that share one configuration directory interfere; default, one at a time (README).
- Question: tree accounting by a cgroup v2 scope delegated to the user on the development machine, as containment also needs (README).
- Question: which crate the shared credential guard, taken by the live tier and smith-bench both, lives in (README).
- Question: where a repository task's bundle is kept durably, so that another machine can run the task (README).
- Question: whether a bundle frozen anew takes another git source than the one its `Cargo.toml` and `Cargo.lock` were frozen with; default, it stays, since a new bundle changes the seed, so the task's version, and parity is shown again (README).
- Question: attempts in parallel, which would need disjoint CPUs; today attempts run serially (README).
- Question: whether `run` and `probe` run on macOS, where an attempt's reflink copies and `/proc` reads are missing and the process group cannot see a descendant that left it; default, they stay Linux's and macOS runs smith-bench's tests alone (README).
- Question: task kinds beyond code, such as chat, research or review, with graders of their own (README).
- Question: how many attempts an audit samples, and who audits them (README).
- Question: whether a commit hook checks that a runtime change's body carries a smoke run (README).
- Question: whether skein's failed call should carry the usage a provider sends with its failure, which smith-bench now reads as unknown; skein's llm area's to answer (README).
- Question: whether a summary counts harness failures by kind, which only reach a result as words; default, not, since that changes the result's format (README).
