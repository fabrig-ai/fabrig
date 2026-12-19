# The worker: unbuilt

What the worker's old documents and drafts asked for that the code does not build, one item a line, with the document it came from.

## Runs and jobs

- One worker log line for each fetch and each check out a hold asks, so that a start assigned again and again shows each attempt that fetched it: `<binary> worker: run <run> attempt <attempt> fetch <repository> <source> into <into>` and `... check out <repository> <commit>`, a job's lines adding `job <kind> <verb>` after its attempt, escaped to one line. (hosted-runs.md, its status)
- One serve line as each assignment, a run's or a job's, leaves for a worker: `<binary> serve: task <task> run <run> attempt <attempt> assigned to worker <name>: <why>`, the why being the claim's cause (a recheck, a retry after a failure or a refusal with its count, or the due reason), a job's adding `job <kind>` after the name. (hosted-runs.md, its status)
- `temper help task` saying rightly what an assignment refused before any model turn leaves: such a start spends a permanent try and its hold says permanent failures, where the page says it may show as an "invalid results" hold. (hosted-runs.md, its status)
- A job's result file missing and one past its bound failing with different reasons; today both fail as `result missing or past its bound`. (jobs.md, its status)
- The key job kind, a gate's key at a candidate by the project's key command, declared and run; the prepare kind running the project's own prepare command, not only temper's merge train; and the lease-guarded `Rewrite` delivery of a prepare job's candidate. (jobs.md, its status)
- Question: a standalone worker past the process's 256 sockets, or past the link's caps, is refused naming a limit no setting raises, or none; whether its refusal should say what to lower, or a key or wider caps should raise them. Default: as they stand until a deployment asks for more. (agent-processes.md and its status)
- Question: a hold naming an agent run's last failure other than a model call's, which would keep one bounded failure text per hold, replaced at each failure, with readers the user picks first, since it may hold tool output, paths or echoed credentials; today the hold names none and serve's operator line is the evidence. Default: the line alone. (hosted-runs.md)

## Checkouts

- Git's invocations in contained process trees, proved empty after they stop; the worker's git runs them as plain child processes. (checkouts.md, checkouts-prepare.md, checkouts-push.md and the worker's README, their status files)
- Proof on a real run that a base with heads merged in prepares, and whether the early start of the `landing-fixes` request (an uncommitted merge) was its fault; only fake git covers it. (checkouts-prepare.md, its status)
- Proof on real git that a producer's start finding its base already contained pushes no merge; only fake git covers it. (checkouts-prepare.md, its status)
- Proof in a real checkout, or a deployment's replay, that a parked producer's delivered and saved edits survive a moved landing tip, repeated questions and a save refused for markers, with a run's own `git commit` as its first edit; and that real producers and their answerers read the clean-merge preparation and the conflict advice rightly. (checkouts-prepare.md and checkouts-push.md, their status files)

## Confinement

- The program's login out of reach: the program's command prefix (Claude Code's `CLAUDE_CODE_SHELL_PREFIX`, set at each launch) running each command through skein's helper in the run's reach less the program's configuration directory, its MCP servers left working, and the program's file tools served by smith on the agent's MCP server in place of its own `Read`, `Write`, `Edit`, `Glob` and `Grep`; with worlds for both, the login in the process story through a command and through a link, and a live check that the prefix wraps every command, background ones included. (confinement draft and its execution file)
- The network confined: commands on loopback alone, in a network namespace of their own, named destinations such as a crate registry reached through a relay the host runs over a Unix socket; the agent reaching only its LLM endpoints and its host's channel. (confinement draft)
- A cgroup per run beneath the worker's delegated one, entered from the first instruction, bounding memory, processes and CPU, ended whole and proved empty, so that programs outliving a forced stop end too; the worker's unit delegated for it. (confinement draft)
- The full view of skein's contained trees for a run: a user namespace with ids of its own, a mount namespace composing its view, a pid namespace, a private `/tmp` and `/dev/shm`, closing what Landlock leaves (file metadata, sockets named by a path, other processes' command lines), with Landlock kept beneath. (confinement draft)
- People apart: each person's runs placed on a user, a machine or a virtual machine of their own, or a host serving one person's accounts. (confinement draft)
- The worker's own git and job hooks, a merge job's pre-merge hook and a base's warm hook among them, run inside a fence rather than as the worker account. (reach.md, and the confinement draft)
- The worker's unit given `ProtectHome` beside its other hardening, as the worker's own account asks. (confinement draft)
- The walks after landing: the live-policy process walk on Linux, three attempts in one project on one worker with the project added then removed without a restart, a marker read readable, denied, readable, and build and git working in the confined checkout; and dev.fabrig.ai's redeploys checking two git directories on an old and a fresh checkout and a confined goal's start event and delivery. (confinement draft's execution file)
- Question: the program's login, once its step comes: both routes closed (commands narrowed through the program's prefix, file tools served by smith) if the live check shows the prefix wraps every command, a relayed login if the program runs on one; the first pass leaves the login within the program's reach. (confinement draft and its status)
- Question: the order after files: the network before a cgroup per run, since leaving data out is the larger harm. Default: so. (confinement draft and its status)
- Question: moving dev's and staging's workers to accounts of their own, a deployment's change that waits for the user's word. (confinement draft and its status)

## Bases

- CI copying the worker's base in place of its own reference checkout: the gate copies `bases/<token>/tree` under a shared lock and compares the base's head with its round's base; the update put in place by an exchange of names under the lock's exclusive hold, with skein's files gaining the shared lock and the exchange first; then the reference checkout and its timer go from dev.fabrig.ai. (warm-bases draft)
- A base per goal branch, for long-lived goals. (warm-bases draft)
- Jobs' checkouts copied from a base, a trial's first, since it builds. (warm-bases draft)
- temper's own index refresh after a copy, each entry's stat rewritten from its copied file without reading it. (warm-bases draft)
- skein's files cloning each file (`FICLONE`) in place of `cp`. (warm-bases draft)
- A finding for a warm hook that fails at several heads running. (warm-bases draft)
- Overlayfs or btrfs snapshots in place of copies. (warm-bases draft)
- Bases on macOS, where APFS clones files. (warm-bases draft)
- Fewer warm jobs where no hook is: none sent for a repository whose last warm found no hook until a landing changes `.temper/hooks/`. (warm-bases draft)
