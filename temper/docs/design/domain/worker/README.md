# The worker

## Purpose

temper's execution host: it hosts the runs of agent tasks and the jobs
the engine assigns. It prepares each run's workspace, starts smith's
agent in a process of its own within its bounds and its reach, pushes
what the run delivers or saves, runs a job's hook or temper's own work in
a checkout, and relays everything else between the run and the engine,
which decides what runs and keeps what must last. A worker runs alone,
as a box's in-process worker, or on a socket to a remote engine.

## Ideas

- **jig's hub with temper's capabilities.** The root composes jig's hub
  (hosted runs, admission, turns, answers), temper's checkout (the
  workspaces), temper's job capability and smith's host domain (agent
  processes). They share no types: the root translates between them by
  small total functions, keeping what each side names a workspace by.
  smith's payloads are decoded and encoded by hand-out in the protocol
  layer; the root links no codec of smith's.
- **Policy is data.** The worker reads no workflow vocabulary. An
  assignment is jig's, with the workstream that keys the checkout and
  smith's charter and transcript as bytes. Temper's shared workspace beside it
  names the repositories, their starts, access and save destinations,
  the documents and files items, and the confinement mode. Runs and jobs
  take resolved checkout addresses only; the worker needs no forge table.
  Sizes and names are checked at the entrance; a violation is an invalid
  start naming the item.
- **A run's life is the hub's,** with temper's parts: prepare the
  checkout, start the agent with the workspace as prepared, serve its
  `deliver` as a push, save at park, unfinished end or cancel, release
  the workspace, and answer with shared reports of landed heads, saves,
  replay conflicts, files left in to-hand or a failed preparation.
- **Agent processes, always:** one per run, also in one process with the
  engine. The agent is temper's own binary, smith's agent shell, pinned
  with its configuration under the worker's root at each start, so a
  running worker's agents are always its own build.
- **A run's reach.** The engine picks confinement by project; only the
  mode crosses the wire. The worker builds the reach from what it
  prepared and its stock paths, and skein applies it at the agent's spawn
  ([`reach.md`](reach.md)).
- **Jobs are numbered kinds:** a number, a verb and whether it delivers,
  declared in the hello with the worker's bounds. Some run a repository's
  hook in the job's checkout (merge, close, finish, trial, warm), found
  and checked without following a link; the rest are temper's own work
  with no process. A merge or close hook exits 0 or 3 with its result
  file; any other exit fails the job with its error output's end. A
  delivering kind pushes what its checkout holds as a fast-forward.
- **A job's output** is each process's stdout and stderr in the order
  read, numbered, labelled and cut into chunks: its head told as it
  comes, its tail kept, and a gap saying what was left out.
- **Stopping without loss.** Told to stop, or asked over its link, the
  worker drains: each agent stops at its turn's end, the rest is cut at
  the drain's bound, and each run saves and answers
  `Cancelled(Shutdown)`, spending no try. Lost contact is borne for the
  grace, longer for a restart the engine announced; an engine back in
  time adopts every run in its same attempt.
- **Admission by watermark:** new work from the engine waits at the
  root's watermark; completions, agent io and answers about admitted
  runs are always taken. The link is read and its deadlines fired on
  every pass, so its pings live under any load.

## Invariants

- The worker keeps nothing durable: claims, transcripts and results are
  the engine's, pushed work the forge's; its checkouts and stores are
  caches, and any worker can take any run.
- Its one forge write is a git push: a delivery, a save or a job's;
  never forced. Everything else touching the forge goes through the
  engine.
- No credential reaches an agent's environment or the disk: LLM tokens
  come as grants on smith's channel; git identities are mapped per
  invocation in the protocol layer.
- A confined attempt never runs unconfined: a worker that cannot fence
  refuses it before preparation, and a failed reached spawn fails it.
- A run's slot comes back only once its agent has exited and its process
  group is gone.
- Turns and answers are kept until the engine acknowledges them.
- A run interrupted by a drain, a stop or lost contact saves first and
  spends no try.
- A job is gone only once its last process's end is told.
- Facts are content-free and best effort: nothing decided depends on one.

## Edges

- **The engine** over jig's channel, with temper's parts in the
  [worker wire](../../protocol/channel.md). The worker takes and returns
  the shared values, not the generated records, within its configured
  limits. Saved-start tag reduction belongs to the engine.
- **smith:** the agent shell and host domain, and the charter it runs.
- **[The checkout](checkout/README.md):** workspaces, stores, bases,
  pushes and saves.
- **[The checkout's git](../../protocol/git/README.md):** each git
  operation run as a fixed sequence of invocations.
- **skein:** io, processes and their groups, and the Landlock reach.

## Decisions

- Agent processes even in one process: the tree is the run's boundary,
  and the agent is always its worker's build (no inline agent).
- The reach is built on the worker, only the mode on the wire: the
  worker knows its paths; the engine knows the policy.
- No unconfined fallback, on any platform, macOS included.
- A kind's meaning is its number: a change of it is a new kind, so no
  job lands on a build that reads it otherwise.
- Output never holds a process up: a slow link costs gaps, not waits.
- A signal an agent hears while its channel is open is told to the
  worker, which leaves the run to its own stop: a stray signal cuts no
  run.
- The worker asks the engine whether a dependency landed rather than
  reading the forge for it.

## In the code

- `temper-worker-domain`: the root (`Domain`, `step`), its routes and
  translations (`route`, `translate`, `hand_out`), agents, jobs, pushes
  and admission, with `Limits` and `WATERMARK`.
- `temper-domain-parts`: the shared workspace and terminal-report types,
  re-exported by `temper_worker_domain::wire`.
- `temper-worker-domain-tooling`: the job capability and its `output`.
- `temper-worker-service`: the worker's service, its settings
  (`worker_settings`, `job_kinds`), the reach (`worker/reach`), the
  program walk and the stop.
- `temper-worker-shell`: the binaries' worker and agent shells, and
  their lines.
- Worlds: `temper/tests/worker` (checkout, domain), `temper/tests/system`
  and `temper/tests/one-process`.

## Contracts

- [`reach.md`](reach.md): what a confined run may reach, and the runs
  refused.
- temper's [worker wire](../../protocol/channel.md) and its schema.

## Open questions

- What a deployment's operators may read of a run's prompts.
- A start past the link's room, made to start rather than refused.
- An agent's ring operations under 4,096, and a relay's or a list's ring
  refused for memory.
- Job output's figures measured from real closes, and processes side by
  side.
- Several workers in one world; checks without an LLM.
- Unbuilt work and the questions awaiting the user: [`unbuilt.md`](unbuilt.md).
