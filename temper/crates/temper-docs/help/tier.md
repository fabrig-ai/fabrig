# Tier

Kind: concept

A tier is a slow check of a branch after changes land on it: each run covers every landing since the last, and its verdict clears them or blames the one whose commit broke a test.

## What it is

- **A tier** is a workflow too slow for a change's CI, such as a
  browser suite or an exhaustive profile. A repository names its tiers
  beside its gates, and each tier names the branch it follows: the
  repository's landing branch, its main, unless it names another, or
  `goal`, the goals' own branches. A landing on a branch no tier
  follows, or one only a tier of goal branches follows, is cleared as
  it lands.
- **A run** covers every landing since the tier's last judged run. One
  run per tier goes at a time, and the next starts at the newest tip
  once the last ends. temper dispatches it on a branch of its own,
  `temper/tier/NAME.N`, made at the commit it runs, and deletes the
  branch when the run ends.
- **A tier of goal branches,** `"branch": "goal"`, checks each goal's
  branch at its newest tip: at most one run per span per branch, one
  at a time across branches. It judges no landing. On red, it reruns
  failed tests alone. Failures that repeat go to the goal holding the
  branch, marked new or still failing; new failures wake it. Green
  says nothing.
- **The baseline:** A newly configured tier first runs at its followed
  branch's current tip as a baseline, without any landing. Baseline
  failures are blamed on no landing and inherited by the next run.
  Subsequent ranges start after the baseline tip. Landings arriving
  during the baseline wait for the next run to verify them.
- **Its report:** the run uploads an artifact, named in the tier's
  settings, holding a JUnit file or one test id per line, and temper
  reads the failing tests' ids from it. A failed run that names no
  test, or whose artifact is absent or unreadable, is a runner's fault,
  never a red.
- **A tip already judged:** if the files the tier reads match a tip
  already run, its receipt judges it without a run; documentation
  every tier ignores clears at once.

## How it changes

- **Green** clears every landing in the run's range.
- **Red** runs the failed tests once more, alone, at the same tip.
  Those that pass are a flake: counted on the tier, blamed on no one.
  Those that failed in the tier's previous run too are inherited,
  blamed on no new landing. A new failure belongs to the one landing in
  the range, or to the first landing whose commit fails it, found by
  running the failing tests alone at each landing's commit, oldest
  first; a landing that changes nothing the tier reads is skipped.
- **A landing's verdict is its own:** red only by the failures blamed
  on it, until a later run passes them, which clears it.
- **A red goes to its goal** as news: the tier, the run, the
  landing's commit, the failing tests blamed on it and the end of
  each failed job's log, waking the goal. The goal repairs it with a
  change naming the red landing (`repairs`, temper help change);
  when a later run passes the failures, the red landing is cleared,
  repaired by that change's landing, and its change's result ends
  `repaired by COMMIT.`
- **Under `wait: landed`,** a red finding holds its tests even when
  dropped or routed. A run that passes its tests clears it, whatever its
  triage state; tests that pass alone count as passed. A many run clears
  nothing. A red filing refused for room waits on the tier, holding its
  tests, and a later run files it oldest first when room is available.
- **A runner's fault,** a lost run or a failed setup, runs the part
  again, up to the project's `tier_retries`. Past them, the tier's run
  task is held, `Tier NAME run N held after K runner faults, last:
  KIND`, until a person releases it, which runs it again.

## What temper guarantees

- **A change lives to cleared:** landed, then verifying, until every
  tier following its branch has cleared its landing, and its result
  comes then (temper help change). Under `"wait": "landed"` in kind 4,
  a change ends at its landing and its tiers judge it later.
- **Bounded:** past the project's verification bound, two hours unless
  set, with no verdict, the change ends landed and uncleared, saying
  so; a later verdict still counts on the tier.
- **Only temper's runs judge:** undispatched workflow runs are not read.

## Acting on it

- **The settings:** a project's landing is `project-landing` (kind 4),
  its repository gates and tiers `project-gates` (kind 5). Landing settings
  take effect at once, except that a change keeps the `by` and `wait` it was
  registered with, and a train takes its shape when it forms. Each repository
  takes new gates at its next train and new tiers at once: a tier run in
  flight keeps its name, and its next run takes the new definition.
  Put a settings file in `landing.json`:

  ```json
  {
    "items": [
      {"setting": {"kind": "project-landing", "project": 1}, "set": {
        "by": "queue",
        "tier_retries": 2, "verification_bound_ms": 7200000
      }},
      {"setting": {"kind": "project-gates", "project": 1}, "set": {
        "repositories": [{"forge": 1, "repository": 7, "gates": [], "tiers": [{
          "name": "browser", "workflow": "browser.yml", "ignored": ["docs"],
          "artifact": "report", "format": "junit"
        }]}]
      }}
    ]
  }
  ```

  Read the current revision with `temper ctl settings show`, then apply:
  `temper ctl settings apply landing.json --against REVISION --key KEY`.
  Stop and restart with the same directories (temper help deployment).
  A setting accepted while running leaves that run's landing unchanged.
  Use project, forge and repository numbers from `project show PROJECT`,
  `forge list` and `forge repositories FORGE` through ctl (temper help ctl).
  Preserve the existing settings: add the tier to the matching repository,
  keeping other repositories, workflow gates, tiers, and the project's
  `by` (`queue` or `turn`). The `repositories` array holds repository
  entries; each repository's `gates` array holds workflow gates beside
  its `tiers`. Set `tier_retries` and `verification_bound_ms` beside the
  project's `by`; the example shows their defaults.
  Set `branch` to another branch's name to follow it instead, or to
  `goal` to follow the goals' own branches. Set `span_ms` to keep a tier's
  runs on one branch at least that many milliseconds apart; none when
  absent. Set optional `description` to what it checks: 1 to 120 UTF-8
  bytes without control characters, shown as Checks on its card and by
  `see settings gates`.
  For goal-sized delivery checks, set `timeout_seconds` in the
  repository's `.temper/hooks/config.toml` under `[deliver]` and
  `[finish]`, for example `timeout_seconds = 900`. A missing timeout
  keeps the agent's bound. The deployment's `forge.hook_timeout_max_ms`
  caps hooks and sets the merge and close jobs' deadlines. It ranges
  from 1,000 to 86,400,000 ms, with a default of 3,600,000 ms, rounded up
  to seconds at each run or job start. Set it in `temper-limits`, which
  also holds `forge.live_copies_per_person`, the deployment's cap on how
  many live copies each person may hold in a project. Neither goes in
  `project-landing`.
- **The report format:** set `format` to `junit` for JUnit reports or
  `lines` for one failing test id per line.
- **The workflow** is dispatch-only and takes the inputs
  `temper_commit` and `temper_key`, and `temper_tests`, the ids to run
  alone, one per line, when temper gives them: it runs only those then.
- **The box's runner:** workflows using `temper-host` execute on the
  host. JavaScript `uses:` actions such as `actions/checkout@v4` and
  `actions/upload-artifact@v3` need compatible Node.js installed there
  as `node`, on `--runner-path` at forge preparation (default
  `/usr/local/bin:/usr/bin:/bin`). After changing that configuration,
  restart the box. Node.js only in an interactive shell is insufficient.
- **Runner capacity:** CI and tiers using `temper-host` share a runner.
  `--runner-capacity` at forge preparation defaults to 1:
  one job at a time, delaying CI and landings. Use
  2 for one single-job tier plus CI, or 3 for two such tiers plus CI.
  Count jobs in multi-job workflows and other repositories too.
  Stop the real-backend box with Ctrl-C or SIGTERM; wait for it to exit.
  A forge's place is chosen when it is set up, and kept with the forge,
  not in `temper.toml`. Keep the same directories; prepared runners keep
  their registration and secrets.
- **ctl:** use `change show TASK --until landed` for such a change
  ending at landing. `change show TASK --until cleared` waits for `cleared` or
  ended landed and uncleared; `verifying` and `red` remain pending.
  Inspect the verdict with `change show TASK`; use `--until changed`
  for panel updates.
  `task release` releases held runs. `task show TASK`'s `asked:` names
  repository, full tested commit and owned branch. Runs, failed-test reruns
  and bisection probes retain commit, branch, forge run number and URL
  after branch deletion and restart. Red pairs commits with owned or
  suspected full IDs; inherited failures blame no landing. Omissions say
  `and N more failing tests; change show TASK`; the panel keeps IDs whole,
  overflow `many tests`. Past ctl's bound, use
  `task text TASK --field specification --from OFFSET`.

## Limits

For the configuration members that need a restart, read `temper help configuration`.

- A repository has at most two tiers in the small profile. A stock run names
  at most 64 failing tests, each id at most 512 bytes; past them its
  failures are many, blamed by landing alone.
- A tier follows one branch: following two takes two tiers.
- Under `"wait": "landed"`, main's red reaches no goal; it is a project
  finding blamed on the landing and goal behind it, filed once for
  failures no uncleared red finding of the tier holds. Goal-branch tiers
  still tell their goals.
