# A run's reach

What a run's agent, and every process it starts, may reach of the
worker's machine, and how the worker asks for it: the third step of
`../../draft/confinement.md` (sections 4, 6 and 9). The fence is
skein's, a spawn's reach: Landlock's file-system rights at its ABI 6,
`no_new_privs`, signals and abstract sockets scoped to the tree, held by
the kernel from the agent's first instruction over everything it starts
(skein's `skein/docs/design/runtime/io/processes.md`, 6). This document
says what the worker asks for, from what, how it checks it, and what it
does when it can't. The configuration a deployment writes for it is
`../../protocol/configuration/reach.md`.

## 1. In one page

- **Each run's agent is spawned with the run's reach** (section 2): its
  workspace's directories, each writable or not; the objects its git
  borrows, read-only; the machine's paths, the toolchains and the caches
  the configuration names; a scratch of its own; the agent's executable
  and configuration; and on a program source, the program, its source's
  directory and the run's files for it. Nothing else: a path no rule
  names is refused (*permission denied*), for the agent, its commands,
  its checks, its searches and its program alike.
- **The worker's, and only the worker's.** The run's workspace comes from
  what the worker prepared for it (section 3); the rest from its
  configuration. Nothing new crosses the engine's wire, and the engine
  never sees a reach (`../../draft/confinement.md`, 6.7).
- **Its own directories stay out** (section 4): a reach never grants a
  path that is, holds or lies beneath the worker's configuration
  directory, its data directory or its programs directory, but what the
  worker grants there itself, one directory at a time.
- **A place of the run's own** (section 5): a scratch, `HOME` and
  `TMPDIR` for the run, made before its agent starts and removed once it
  has gone, and on a program source a directory for the program's files.
- **Caches by their way** (section 6): read-only, written by the host
  alone; writable per workstream, made and removed with its workspace;
  or shared writable, the configuration's explicit choice, named as a gap
  in each run's start event.
- **The environment points tools at their places** (section 7): the
  scratch, each toolchain's and cache's variables, given at the agent's
  spawn and taken by smith over its configured environment.
- **Checked at start, refused by name** (section 8): a worker that cannot
  restrict a tree refuses the runs that rely on the fence, naming why,
  when its configuration or `--confine` asks for the fence.
- **Told** (section 9): the worker's journal says, at its start, whether
  its runs are confined, and at each run's start, the run's reach or that
  it has none; smith's instructions tell the run what its commands see.
- **macOS** (section 10): no reach; each start event says commands are
  not confined.

## 2. What it grants

The rights are skein's sets (`Rights`, skein's
`skein/docs/design/runtime/io/processes.md`, 6), as the draft's table
gives them (`../../draft/confinement.md`, 6.2):

| Beneath | Rights | For |
|---|---|---|
| each repository's work tree, its `.git` (the run's git directory) within it | writable: `FULL`; read-only: `READ_EXECUTE` | a run with a workspace |
| the documents' directory | by its way, as a repository's | a run holding documents |
| each repository's borrowed objects: its worker's git directory's `objects`, and its store's `objects` | `READ` | each repository |
| the machine's paths (`reach.machine`) | `READ_EXECUTE` | every run |
| `/dev/null`, `/dev/zero`, `/dev/full`, `/dev/random`, `/dev/urandom` | `READ_WRITE_FILE` | every run |
| `/proc` | `READ` | every run |
| each toolchain | `READ_EXECUTE` | every run |
| each read-only cache | `READ_EXECUTE` | every run |
| each writable cache: a shared one's path, or the workstream's own directory | `FULL` | shared: every run; the workstream's: a run with a workspace |
| the run's scratch | `FULL` | every run |
| the run's program files (section 5) | `FULL_BUT_EXECUTE` | a run on a program source |
| the source's configuration directory, `<programs>/<source>` | `FULL_BUT_EXECUTE` | a run on a program source |
| the program's executable, through its links | `READ_EXECUTE` | a run on a program source |
| the agent's pinned executable and configuration (`agent-processes.md`, section 1) | `READ_EXECUTE`; `READ` | every run |
| each file the pinned configuration names for the agent to read (trust roots), or to write (an event stream) | `READ`; `READ_WRITE_FILE` | as it names them |
| the directory the box fetched `rg` into, where it did (`../../draft/archive/box-ripgrep.md`, 5) | `READ_EXECUTE` | every run, on such a box |

- **Nothing else is granted:** not the worker's root, its git directories
  but their objects, its stores but the objects a repository borrows,
  another workspace, another run's scratch, the kept marks, the secrets,
  another source's directory, the git component's home, `/tmp`,
  `/dev/shm`, `/dev/tty` or any home.
- **The documents' and the repositories' ways** are the workspace's,
  which the run's start tells smith too (`hosted-runs.md`, 1.1): what may
  be written is the same for smith's tools and the kernel.
- **The objects a run's git borrows** are read beneath the worker's git
  directory as well as the store's, since a check out writes the file
  contents it fetches there and a commit of the worker's is written there
  (`../../protocol/git-operations.md`, 1.13); nothing else of the
  worker's git directory is reached (`../../draft/confinement.status.md`,
  Design departs).
- **Granted once:** a path beneath another rule with at least its rights
  takes no rule of its own, so merged `/usr`'s `/bin`, `/lib` and `/sbin`,
  which lead into `/usr`, cost nothing.

## 3. Where its paths come from

- **The workspace, as the worker prepared it.** A run's preparation is the
  engine's: each connector that plans answers its run's workspace with its
  brief (jig's `jig/docs/design/domain/engine/preparation.md`, 3), and the
  worker prepares it from the items (`checkouts-prepare.md`). The
  directories it made, each named with whether it may be written, are the
  ones the worker gives smith's start (`hosted-runs.md`, 1.1, *Charter*),
  and the same list is the reach's workspace part: each repository's
  work tree and its documents' directory, each by its way, and each
  repository's borrowed objects. The workspace's own answer to the hub
  carries nothing new (jig's `jig/docs/design/domain/hosts/README.md`, 6).
- **The configuration, resolved once.** The machine's paths, the
  toolchains, the read-only and shared caches' paths and the scratch's
  parent are the deployment's facts
  (`../../protocol/configuration/reach.md`). The worker's start resolves
  each to the path it leads to, so that no link is left on its way: skein
  resolves a rule's path beneath its root and refuses an absolute link
  there (skein's `skein/docs/design/runtime/io/processes.md`, 7), and the
  kernel checks the file a path reaches, not the path. `/etc/resolv.conf`,
  a link into `/run` on many machines, is granted as its target. Each
  later spawn uses the paths as resolved then; a link moved since is
  found by the next start.
- **The roots.** Each rule names a path beneath a root the worker holds:
  `/`, opened at its start, for the configured paths, the machine's and
  the program's executable; its root directory for its own directories
  (`../../protocol/git.md`, section 2); the scratch's parent where the
  configuration puts it elsewhere; the programs directory for a source's
  directory.
- **What the worker knows at the spawn.** The agent is spawned before its
  start is sent (`agent-processes.md`, section 1), so the spawn reads the
  run's workspace and grants from what the worker's root holds for that
  run, as the start will carry them: its directories, and whether a grant
  names a program source.

## 4. Checked against itself

- **The worker's own directories are never granted** by a configured
  path: one that is the configuration directory, the data directory or
  the programs directory, that holds one of them, or that lies beneath
  one of them, refuses the worker's start, naming its key and the
  directory it would reach (`../../protocol/configuration/reach.md`,
  section 2). So a machine path of `/var/lib/temper`, the home holding a
  worker's data, is refused, and `/var/lib/temper/.rustup` beside it is
  not.
- **Beneath them, the worker's own grants, one directory at a time:** the
  run's workspace's directories and borrowed objects, its scratch and
  program files where their parent is the default, its workstream's
  caches, the agent's pinned copies, and on a program source that
  source's own directory. Workspaces and program directories may lie
  beneath the data directory, and are granted so, never by an ancestor.
- **Within skein's bounds:** a reach holds at most 64 rules, and the
  spawn's program, arguments and environment at most 61,440 bytes
  (skein's `skein/docs/design/runtime/io/processes.md`, 6). The worker's
  start counts the most a run can need: the fixed rules of section 2 as
  resolved, the configuration's, and three for each repository a
  workspace may hold (`checkout.repositories`) and one for its documents;
  and the most its spawn's environment can hold. Past either it refuses
  to start, naming `reach` and the count, so that no run meets the bound
  at its spawn.
- **A spawn the kernel refuses for its reach,** after a start that found
  every path (a configured path removed since, `Unenforced::Rule`): the
  run's agent could not be started (jig's
  `jig/docs/design/domain/hosts/hub.md`, 3, *the agent failed*), and the
  worker's journal names the rule's path, the key it came from and the
  error.

## 5. The run's own directory

- **Made before its agent's spawn,** private (0o700), beneath the
  scratch's parent: by default `scratch` in the worker's root
  (`../../protocol/git.md`, section 2), otherwise the directory
  `reach.scratch` names, which the worker's start makes private if
  absent and checks as it checks its root. Its name is the worker's,
  unique among its runs. Beneath an explicit parent the worker keeps its
  own scratch and trash together, on the same filesystem, so that it can
  set a run's directory aside without touching other users of the parent.
- **It holds two directories:** `scratch`, the run's `HOME` and `TMPDIR`
  and its agent's working directory; and, on a program source,
  `program`, where smith keeps the run's files for its program, its
  instructions and MCP configuration among them (smith's
  `smith/docs/design/protocol/programs-claude-code.md`, 1.1), named to the
  agent at its spawn (section 7).
- **Why a directory for the program's files:** smith kept them beneath
  the programs directory's `.runs`, one directory per program, its name
  drawn from the run's entropy; granting `.runs` would grant every run's,
  their MCP configurations' secrets among them, and a program's command
  line, which `/proc` shows any process
  (`../../draft/confinement.md`, 6.5), names its directory. And
  they stay beside the scratch, not in it, so that the step that narrows
  the program's commands can leave them out
  (`../../draft/confinement.md`, 5.3).
- **Removed once the run's agent has gone,** its process exited and its
  group ended, whatever the run's end; a start removes every one a
  previous life left. A run's next attempt gets a new one: nothing in it
  is saved, and nothing in it is trusted.

## 6. Caches

A cache one run writes and another reads carries whatever the first put
there (`../../draft/confinement.md`, 6.4). Each is named in the
configuration with its way and its variables
(`../../protocol/configuration/reach.md`, section 1):

- **Read-only:** a path the host writes, by a deployment's own job and
  never a run's; runs read and execute it. A crate registry the host
  fetches ahead is one.
- **Per workstream:** a directory of the workstream's own,
  `caches/<token>/<name>` beside the workspace's git directories in the
  worker's root, keyed as the workspace is (`checkouts.md`, section 1):
  made empty when the workspace is made from empty, kept while the
  workspace is held or kept for its run (`checkouts.md`, section 26), and
  set aside when the workspace is made again or at a start that sets the
  workspace aside. A run with no workspace has none, and its variables
  are not set.
- **Shared writable:** a path every run writes, the configuration's
  explicit choice (`../../draft/confinement.md`, 6.4), since one run may
  plant what the next builds from. Each run's start event names it as
  that gap (section 9).

## 7. The environment

- **Given at the agent's spawn,** per run, as the agent process's own
  environment: `HOME` and `TMPDIR` name the scratch; each toolchain's and
  each cache's variables name its path, a workstream cache's the run's
  workstream's directory; on a program source, `SMITH_PROGRAM_FILES`
  names the run's program files; and `SMITH_REACH` says the run's tree is
  restricted. smith gives every variable but its own to the run's
  commands, checks and program, over its configured environment of the
  same name (smith's `smith/docs/design/protocol/agent.md`, section 3).
- **The configuration's environment** (`../../protocol/configuration/worker.md`,
  section 1) still gives the rest: `PATH`, the locale, a tool's
  settings. A variable a toolchain or a cache names replaces one of the
  same name there, for every run.
- **Without the variables** Rustup and Cargo look beneath `HOME`, the
  scratch, and find nothing; with them, a toolchain's install is read and
  its downloads land in a cache.

## 8. The startup check, and the runs it refuses

- **At the worker's start,** once its configuration is read and its runs
  are confined, it asks skein whether it can restrict a tree
  (`Kernel::can_restrict`, skein's
  `skein/docs/design/runtime/shell-startup.md`, 1.4), which spawns a
  restricted child and answers that it can or the `Unenforced` a reach
  would meet. Each binary that hosts a worker, `temper-box` and
  `temper-worker`, hands its arguments to skein's helper's dispatch on
  its `main`'s first line, so that the helper runs.
- **When it can't,** the worker starts and serves, and refuses each
  assignment that relies on the fence: one whose items name a workspace,
  since commands run in a workspace alone (smith's shell and a delivery's
  checks), or whose grants name a program source, whose built-in file
  tools follow links (`../../draft/confinement.md`, 2.1). It refuses it at
  its entrance, before anything is prepared, as an invalid start with
  words (jig's `jig/docs/design/domain/hosts/hub.md`, 3), so the attempt
  ends as a permanent failure whose reason is the words: `this worker
  cannot confine its runs: ` and the `Unenforced`'s words, then `; fix
  that, or set reach.unconfined = true in its temper.toml and remove any
  command-line opt-in`. An assignment with neither runs, its tools bound by smith's own checks.
  - **Why a workspace, and not the shell alone:** which tools a charter
    grants is smith's to read, and a run with a workspace and no shell
    costs little to refuse on a machine that can't restrict.
  - **Why a permanent failure, not busy:** a busy refusal waits without
    bound and says nothing; this one reaches the task's reason, where a
    deployment's first try says what is missing.
- **Unconfined by default or by its word:** no `[reach]` or the stock
  empty `[reach]` asks for no check and no reach, as does
  `reach.unconfined = true`. Runs have no private scratch or reach
  variables and reach what the worker account can. Custom paths or
  `reach.unconfined = false` opt in; `--confine` overrides an opt-out
  without changing the file (`../../protocol/configuration/reach.md`,
  section 3). For an invocation with `--confine`, removing the switch
  restores the file's choice.
- **Inside a container,** whether its seccomp profile admits Landlock's
  calls is this check's to find, and its words say so.

## 9. The start event

The worker's journal, where a deployment reads its notes:

- **At its start,** one line: its runs are confined; or it cannot confine
  them, the `Unenforced`'s words, and that runs with a workspace or a
  program source are refused; or they are unconfined by
  `reach.unconfined`, by default with stock paths, or because the file
  has no `[reach]`; or, on
  macOS, commands are not confined. And for
  each directory of the agents' `PATH` that no rule grants, one warning
  naming it, so that a first try says which toolchain is missing.
- **At each run's agent spawn,** one line naming the run and its attempt
  and its reach: each granted path with its rights, its workspace's by
  name and way; or that it is unconfined, by the configuration's word or
  by default; or
  on macOS that its commands are not confined. Each shared writable cache
  in its reach is named there too, as a cache writable between
  workstreams.
- **At a refusal** for the fence (section 8), one line naming the run and
  the words its task's reason carries; at a spawn refused for its reach,
  the rule's path, its key and the error.

## 10. macOS

skein refuses every spawn with a reach on macOS (`Unsupported`), so the
worker asks for none there: each run's agent is spawned as an unconfined
one, and the start events say that commands are not confined. Nothing is
refused for it: macOS keeps smith's tools' checks and the program's
permission prompt and no more (`../../draft/confinement.md`, section 9).
The configuration's `[reach]` is read and checked as anywhere.

## 11. What it leaves

- **What Landlock leaves at ABI 6** (`../../draft/confinement.md`, 6.5):
  a file's metadata, a socket named by a path, another process's command
  line in `/proc`. So a credential never goes in a command line.
- **The network,** a cgroup per run and the full view are later steps
  (`../../draft/confinement.md`, 5.4 to 5.6).
- **The program's login** stays within its program's reach, its commands'
  included, until the program's commands are narrowed
  (`../../draft/confinement.md`, 5.3 and section 10).
- **A process that leaves its group** outlives the run's stop with the
  run's reach, until a cgroup per run ends its tree whole
  (`../../draft/confinement.md`, 5.5).

## 12. Testing

- **Worlds** (`../../draft/confinement.md`, 8.2): the worker's worlds
  host a confined worker and check that every spawn of a run's agent
  carries a reach, and that it is the run's: its directories with their
  ways, its borrowed objects, the configured machine paths, toolchains
  and caches, its scratch, and on a program source its program's
  directories. A referee fails a world in which a confined worker spawns
  a run's agent with none. No kernel: a world's machine plays a hosted
  service's reached spawn as the simulator does, keeping its reach for
  the world to check (skein's `skein/docs/design/testing/README.md`, 4).
- **Focused, against fakes** (`../../draft/confinement.md`, 8.3): a
  worker that cannot restrict refuses a run, and says why in its
  journal; Linux's alone, by name (`../../testing/macos.md`, section 3).
- **After landing,** `process-temper`'s confinement story
  (`../../testing/process-tier.md`).

## 13. Later

- **A job's hooks** (`jobs.md`) run a repository's code as the worker's
  user, outside any reach: a merge job's pre-merge hook among them.
  Spawning them with a reach of their own is a step of its own.
- **The worker's own git** runs outside any reach, as the host's.
