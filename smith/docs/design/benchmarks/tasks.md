Contract: the benchmark task, suite and agent-configuration forms under `smith/benchmarks/` (`tasks/`, `suites/`, `agents/`) and how a task is judged; task authors, `smith-bench check` and `calibrate`, which write and read them, and every committed calibration, summary and baseline depend on it.

# Benchmarks: tasks, suites and pins

The forms a person writes for the harness, and the rules a run reads them
by. The area's map is [`README.md`](README.md); results and statistics are
[`results.md`](results.md); logins and isolation are
[`isolation.md`](isolation.md). Each form is TOML, read strictly: an
unknown field, or a model tier that does not resolve, refuses it, and
`smith-bench check` validates every task, suite, tier, price, pin, summary
and baseline offline.

## Kinds

| Kind | Judged by | Default design | Cost per attempt (estimate) |
|---|---|---|---|
| probe | every check passes | one attempt, rerun once on failure | seconds to a minute |
| fixture | the grader's pass rate, and metrics against another arm | interleaved arms, at least five attempts each | minutes |
| repository | the grader's pass, and large effects only | three attempts per agent | tens of minutes |

- **A probe forces one behaviour.** Its prompt leaves the model no choice
  ("with one `write` call", "delegate with `max_turns` 3"); its seed is
  tiny and its outcome exact. One that cannot be calibrated on the small
  tier at low effort names a higher effort and says why. Its outcome
  checks hold for any agent; its event checks read smith's stream, and
  hold smith to its contracts or count what the prompt asks of the model.
- **A probe is calibrated** before it gates anything: before it joins
  `smoke`, and before its failure in `probes` counts as a regression.
  `probes` lists every probe and variant, calibrated or not; its task
  file's `[calibration]` block, one per task and one per variant, says
  which. Calibrated means ten passes within at most twelve attempts on the
  binary it guards, the other attempts failed only by the model, never by
  smith (a model deviation), and a failure on the binary before the fix
  or, for a behaviour already in place, on a control arm. Where neither
  can run, as for a behaviour older than the oldest binary the harness
  runs that no setting turns off, the block says why, and the calibration
  stands on its passes. A probe that cannot fail guards nothing. A
  calibration stands while the variant's prompt, seed and checks keep the
  digests its block records; a new task version that changes none of them
  for a variant keeps that variant's block.
- **A fixture** has a hidden grader, run after the agent has exited.
  Every healthy agent passes it, so it tells agents apart by time, tokens
  and cost. **A repository task** is frozen with every dependency
  vendored, so that it builds offline for good and its grader may rely on
  that commit's interfaces. Every grader fails on the seed and passes on
  the task's reference solution, and the reference passes the task's
  outcome and protected checks; `smith-bench validate` shows it.
- **A large effect** is the repository kind's only claim across agents:
  for a metric both observe, the two arms' observed ranges over their
  attempts do not overlap. Overlapping ranges claim none, and a missing or
  lower-bound value keeps its reason and claims no separation.

## Checks and judgment

- **Outcome checks** are agent-neutral, read once the agent's tree has
  ended: a file's content, digest, absence or pattern; protected files;
  writes outside the workspace and the attempt's private directories;
  the end and, for smith, its exit code and the words on its standard
  error; the grader's commands.
- **Event checks** read smith's event stream: a closed set of named,
  typed checks with parameters, such as "one `write` call with
  `input_bytes` of at least N, `written`", each with an offline test.
- **Passive checks** run on every attempt; a task that expects a failure
  names those it waives. A failed check carries its evidence: the records
  or files it read. On every smith attempt they hold one
  `session.started`, one `run.completed` per run and one `session.ended`,
  the exit agreeing with the answer; no authoritative record lost; the
  teardown within the agent's bound and not forced; every started
  response and tool call completed, every conversation closed, every
  message with exactly one terminal; the responses' spend summing to the
  run's; no `limit` failure the task does not expect; and headroom
  against each limit, with a warning at half. On every attempt of any
  agent: the tree ended, protected files unchanged, nothing written
  outside the workspace and the private directories, no read of the
  benchmark tree seen.
- **What decides.** A probe names its deciding checks. A graded task (a
  fixture or a repository task) decides on its end, its grader, its
  protected files and its tree's end. A passive check that cannot be
  observed for an agent is reported beside and audited, and decides
  nothing.
- **Whose failure.** A failed deciding check is the model's when it
  judges what the prompt asks of the model: the answer, the files, a
  report of what the model was told (`budget-report`), and how many calls
  of a tool it makes where the prompt prescribes the number
  (`call-count`). It is smith's when it judges smith's contracts: its
  records, a call's verdict, a request's tool choice or content, a bound,
  the window. An attempt that completed, and whose failed deciding checks
  are all the model's, is a model deviation; any other failure is
  smith's. A deciding check of smith's contracts left unavailable, other
  than "not exercised", leaves the attempt unjudged: neither smith's
  failure nor a deviation.
- **Not exercised.** Some of smith's contracts apply only once their
  condition arises: a call past a bound, a call that lasts over 60 s, a
  window at its compaction threshold. A check of such a contract, in an
  attempt where its condition never arose, is "not exercised": neither a
  pass nor a fail. In a calibration the attempt counts like a model
  deviation: never a pass, and within the attempts the model may fail. A
  check that cannot tell whether its condition arose, because a record it
  reads is missing, is unavailable instead, and leaves the attempt
  unjudged.
- **A count is the model's only where smith's side is checked.** A task
  whose windows compact also decides on `compaction-carried`: each
  compaction's request holds a result for each call its window owes it,
  and the window after it opens with that compaction's summary. With that
  check passing, a summary that misstates or drops what it was given is
  the model's, and so is the count that follows from it.
- **A request smith retried** is judged through its retry. A request that
  failed with no blocks made no calls, and its prompt is the one its retry
  sends, so the failed request's missing usage leaves no check
  unavailable. A failure smith did not recover from is the attempt's end.

## The task: `tasks/<kind>/<id>/task.toml`

```toml
id = "large-write"
version = 1
kind = "probe"
guards = ["smith-domain-tools", "smith-protocol-llm", "smith-domain-session"]
tier = "small"
deadline_seconds = 120
seed_sha256 = "..."
prompt = """
Create numbers.txt containing the integers 1 to 6000, one per line, \
with a single write call. Then finish.
"""

[[outcome]]
check = "file-digest"
path = "numbers.txt"
sha256 = "..."

[[event]]
check = "tool-call"
tool = "write"
input_bytes_at_least = 16384
verdict = "written"
```

| Field | What it holds |
|---|---|
| `id`, `version`, `kind`, `title` | `version` changes with the prompt, seed, grader or checks; results of different versions are never compared |
| `guards`, `behaviours` | the smith packages whose behaviour the task guards, by package name; the design's names for what is guarded |
| `tier`, `effort` | the model tier; an effort only where calibration needs one |
| `prompt` | delivered whole, through a file or standard input |
| `seed_sha256`, `working_directory` | the frozen seed's digest; a seed-relative directory the agent starts in, the seed's root when absent |
| `deadline_seconds`, `estimate` | the hard deadline on the attempt's process tree; seconds and tokens, until measured |
| `[budget]` | turns, time and spend, given to each agent as far as it takes them |
| `[smith]`, `[environment]` | settings overrides, passed as `-c` settings, never through the seed; variables the agent's commands see |
| `setup`, `protected` | commands that warm caches outside the timer, with the agent's own build profile; files that must not change. A task that builds warms its build in `setup`. A task never protects a path its prompt asks the agent to change: that the seed's tests still pass is its grader's, which holds a copy of them |
| `[[outcome]]`, `[[event]]`, `[[grade]]`, `waives`, `deciding` | the checks; the passive checks the task expects to fail; the checks that decide its verdict |
| `[calibration]` | a probe's calibration, per task and per `[[variant]]`, written by `calibrate` and committed with the summary it names: the arm's commit and SHA-256, the date, that summary, the attempts run, the passing attempts, the model deviations, the control and the attempts that failed before, and the digests of the variant's prompt, seed and checks. A probe without one gates nothing |
| `repetitions` | where the kind's default does not fit, as for a probe judged on a median |
| `[[variant]]` | a named change to the prompt, overrides or checks, reported as a task of its own (`large-write/oversized`) |
| `[[person]]`, `input_end` | for an interactive task: the scripted person's lines, each sent at the start or when an event the task names is observed, and when input ends |

- **A guard** is a smith package's name: the `[package]` name of the
  `Cargo.toml` at the smith tree's root, in `benchmarks/`, or in a
  directory under `crates/`, `testing/` or `tests/`; `check` refuses a
  guard that names none. Behaviour that spans several crates names each
  of them, and a probe of the harness itself names `smith-bench`.
- **Budgets in a comparison.** Every agent's own limits sit above the
  task's hard deadline, the bound they share: a fixture or a repository
  task names no `[budget]`, so smith runs on its run defaults, and `check`
  refuses such a task that names one, or whose `deadline_seconds` is not
  below the defaults' `budget.seconds`.
- **`seed/`** is the workspace as the agent first sees it, committed in a
  fresh repository the agent's configuration trusts, its digest in the
  manifest. It holds no `.smith/` settings unless the task is about
  them, never `benchmarks/`, and no file of any grader or reference. A
  seed's instructions are its `AGENTS.md`, given to every agent whole
  through the file that agent reads. A repository seed is the bundle's
  manifest (source commit, vendored pins, digest); the bundle lives in the
  harness's data directory. Every check that reads the seed, the
  protected files' included, reads what the workspace was copied from:
  the bundle, for a repository task.
- **`grader/`** holds hidden tests and their data. Each `[[grade]]`
  command runs after the agent's tree has ended, in a copy of the final
  workspace with the grader beside it, under a deadline, in its own
  process group, with bounded logs; its exit is its verdict. Each grader
  holds a copy of the seed's own tests and runs them against the agent's
  work, so that a weakened test cannot hide a regression.
- **`reference/`** is a solution, applied to the seed to validate it; a
  task's references add the tests its prompt asks for.
- **A graded task's prompt** asks for nothing a pinned agent as shipped
  cannot do, and invites no delegation.

## The suite: `suites/<name>.toml`

```toml
name = "smoke"
tier = "small"
design = "single"              # or "interleaved"
repetitions = 1
rerun_failed = 1
max_wall_seconds = 600
max_tokens = 100000
tasks = ["probes/first-request", "probes/budget/wrap-up"]

[[agents]]
agent = "smith"
provider = "codex"
config = "everything"
```

A suite names its tasks (`<kind>/<id>[/<variant>]`, or by kind and
behaviour under `[[select]]`), its agent configurations, each optionally
limited to some of the suite's tasks, a tier overriding the tasks' own,
its design, repetitions and budgets, and its arms (`[[arm]]`) and
`reference` where it compares. A suite may give one task repetitions of
its own (`repetitions_by_task`), as `parity` does; `change` marks a suite
of two smith arms, a change and its parent, named when it runs. A task
listed under `when_asked` runs only when a run names it (`--include`). A
new schedule is a new file.

An attempt whose every provider request was refused with a 4xx status
before any output charges no tokens to the suite's `max_tokens`; its usage
stays unavailable. An attempt whose total tokens miss only retried
failures charges the total's lower bound, what the provider reported, and
the suite goes on. Any other unknown in an attempt's total stops the suite
as incomplete, since what it would charge is not known.

## Agent configurations: `agents/`

- **`agents/<agent>/`** holds pinned configurations, each for a stated
  version of the agent, changed only by commit. "Vanilla" is the agent's
  defaults plus this file. A pin freezes the agent's provider, version and
  exact configuration bytes. A suite's agent configuration is an agent, a
  provider, a pinned configuration and a tier, and its digest is in every
  result's identity.
- **A comparison's pin changes nothing the agent ships** but what the
  attempt must own: its paths (home, temporary directory, caches, trace),
  its model and effort, its account, one of the harness's, and the keys
  that keep it unattended and isolated. It restates no default. An
  experiment's arm names each key it changes, and only those. A probe that
  needs another value, a small window or an empty brief, names it in its
  own task's `[smith]` overrides.
- **`agents/models.toml`** maps each tier and provider to a model and an
  effort, pinned: the working tier changes by commit when the user's
  working model does, so that a comparison never mixes models. A new tier
  is an entry; a new model for a tier starts new baselines. A tier's model
  is one smith's presets declare, so that smith runs it as it ships.
- **Providers are a closed set:** `codex` for OpenAI's models, which smith
  and Codex run, and `anthropic`, which smith and Claude Code run. Each
  result records the model and effort asked for and those the agent
  reports; a mismatch is flagged.
- **`agents/smith/accounts.toml`** declares the accounts and endpoints
  every smith attempt's settings layer holds; its use is
  [`isolation.md`](isolation.md)'s.
