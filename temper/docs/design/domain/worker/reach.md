# A run's reach

For a confined attempt the worker asks skein to restrict the agent at spawn. From its first instruction, the agent and every process it starts inherit Landlock's file-system rights at ABI 6, `no_new_privs`, and signals and abstract sockets scoped to the tree (`skein/docs/design/runtime/io/processes.md`, section 6). An unconfined attempt gets no such restriction: its processes have the worker account's access.

## 1. In one page

The engine chooses the mode when it assembles the assignment from the task's project and the deployment's `run-confinement` setting (`../root-translation.md`, section 2.1). Only the mode crosses the wire; the worker builds the reach. An assignment without `Items` is unconfined; jobs neither set nor read the mode. The box's in-process worker and a worker on a socket follow the same rule (`../../protocol/channel.md`, sections 4 and 7).

The worker retains the assigned mode before discarding empty workspace items. Mode alone calls for neither checkout nor saving, and grants no workspace paths. The attempt keeps its mode while queued, during preparation, at spawn, through cleanup and across a reconnect that adopts it. A settings edit neither restarts the attempt nor changes its files, grants or environment. A new assignment, including a retry or resume, gets a new decision.

Whether this worker **can** restrict a tree is a startup fact. Whether it **must** restrict one is the assignment's fact. A ready worker serves both kinds of attempt within its ordinary places; one without a usable fence serves unconfined attempts and refuses confined ones before preparation (section 8).

## 2. What it grants

Only a confined agent's spawn carries these rules. Rights are skein's (`skein/docs/design/runtime/io/processes.md`, section 6).

| Beneath | Rights | When granted |
|---|---|---|
| each repository's work tree, including the run's `.git`; the documents' directory | `FULL` if writable, `READ_EXECUTE` otherwise | for each prepared directory, by its workspace access |
| each repository's worker git directory's `objects` and its store's `objects` | `READ` | for the objects its git borrows |
| the stock machine paths (section 3) | `READ_EXECUTE` | every confined attempt |
| `/dev/null`, `/dev/zero`, `/dev/full`, `/dev/random`, `/dev/urandom` | `READ_WRITE_FILE` | every confined attempt |
| `/proc` | `READ` | every confined attempt |
| the run's scratch | `FULL` | every confined attempt |
| the run's program files; the source's configuration directory, `<programs>/<source>` | `FULL_BUT_EXECUTE` | on a program source |
| the program's executable: the file its path leads to at this spawn, through its links (section 3) | `READ_EXECUTE` | on a program source |
| the pinned agent executable and pinned configuration (`agent-processes.md`, section 1) | `READ_EXECUTE`; `READ`, respectively | every confined attempt |
| each supplemental file the pinned configuration names: trust roots or an event stream | `READ`; `READ_WRITE_FILE`, respectively | as named |
| the directory the box fetched `rg` into | `READ_EXECUTE` | on a box that fetched it |

The worker grants nothing else. It grants neither the worker's root nor a whole store or worker git directory. The run borrows objects from both: checkout fetches contents and the worker writes commits in the worker git directory, whose alternates lead to the store (`../../protocol/git-operations.md`, section 1.13). Other workspaces and runs' scratch, marks, secrets, other sources, the git component's home, `/tmp`, `/dev/shm`, `/dev/tty` and users' homes have no rule. A path already beneath a rule with at least its rights takes no rule of its own.

## 3. Where its paths come from

- **Workspace.** The worker grants the directories it prepared from the workspace items (`checkouts-prepare.md`, section 1), each with the same access it tells smith at start (`hosted-runs.md`, section 1.1), and the corresponding borrowed objects. The attempt's grants tell the worker whether it uses a program source; the pinned agent configuration identifies any supplemental files.
- **Stock machine paths.** `/usr` whole; `/bin`, `/sbin`, `/lib`, `/lib32`, `/lib64` and `/libx32`; and in `/etc` the certificates (`/etc/ssl`, `/etc/ca-certificates`, `/etc/pki`), resolver (`/etc/resolv.conf`, `/etc/hosts`, `/etc/host.conf`, `/etc/gai.conf`), name service (`/etc/nsswitch.conf`, `/etc/passwd`, `/etc/group`), locale (`/etc/locale.alias`), time zone (`/etc/localtime`, `/etc/timezone`), loader (`/etc/ld.so.cache`, `/etc/ld.so.conf`, `/etc/ld.so.conf.d`) and alternatives (`/etc/alternatives`). An absent stock machine path is omitted. Neither `/opt` nor a toolchain install outside the stock paths is added.
- **Resolved once.** At Linux startup the worker resolves stock machine paths through their links to their targets. For example, `/etc/resolv.conf` may lead into `/run`, and `/bin` beneath `/usr` may need no separate rule. A later spawn uses the resolved paths; a settings edit does not resolve them again. Only the stock machine paths are resolved once: the program's executable is not resolved at startup. Skein opens each rule beneath its held root and refuses an absolute link on the way (`skein/docs/design/runtime/io/processes.md`, section 7).
- **The program, at each spawn.** On a program source, each confined spawn follows the program's configured path through its links again, before its run directory is made, and grants the file they lead to then. A program that updates itself by moving its link, as Claude Code moves `~/.local/bin/claude` from one `versions/` file to the next, is granted its new file at the next attempt, with no restart; the run still starts the program by its configured path. The worker reads each link with skein's `ReadLink`, beneath its root on `/` (`skein/docs/design/runtime/kernel-files.md`, section 2), one path component at a time, as the kernel resolves a path: a relative target from the link's directory, an absolute one from `/`, `..` never above `/`, and at most 40 links. What the path leads to must be a regular file whose path fits a rule, and must not be, or lie beneath, the worker's root or its configuration, data or programs directory (section 4), so that a link moved by anyone with the worker account's access cannot hand a run a directory or the worker's own files. A path that leads nowhere (a broken link, a missing file or directory), one past 40 links, and one leading to what the worker refuses each fail that attempt alone, as an agent that could not be started (section 8), naming the configured path, the path the walk reached and why. The worker serves on, and the next attempt resolves again. An attempt keeps the grant it started with: a link moved after its spawn leaves that attempt's program unable to run, which the program's status check reports as such, never as a sign-in (`smith/docs/design/protocol/programs-claude-code.md`, 1.1). The walk is the worker's, since it is the one path a spawn resolves; a tree's walk reads links without following them.
- **Roots.** The worker holds `/` for the machine paths and the program executable, its worker root for its own directories (`../../protocol/git.md`, section 2), and the programs directory for the source directory. No scratch root comes from outside the worker.

## 4. Checked against itself

A resolved stock path must not be, contain or lie beneath the worker's configuration, data or programs directory; the program's executable, resolved at each spawn (section 3), must not be or lie beneath one of them or the worker's root. These directories are not grants. Within them the worker grants only the paths it selects for the attempt: its prepared workspace and borrowed objects, scratch, pinned files, and, for a program, its files and its own source directory. It does not grant their common ancestor.

At preflight the worker checks the largest confined spawn: the fixed and conditional rules of section 2 after resolution, the program's executable counted as a rule of its own wherever it may lead, up to three rules per repository (`checkout.repositories`) and one for documents. A reach fits 64 rules; each rule path is relative, without NUL and at most 4,095 bytes. The entire reached command, including arguments and environment, fits skein's 61,440-byte bound, counted as skein counts it (`skein/docs/design/runtime/io/processes.md`, section 6). A fence-only path, overlap or bound failure makes confinement unavailable, naming the path or bound and count. It is not a reason to refuse ordinary unconfined work.

A successful preflight is not a promise that a later reached spawn will succeed. If a target has gone away or a rule cannot be built or enforced, the confined start fails; the worker never retries the spawn with fewer rules or no reach (sections 8–9).

## 5. The run's own directory

Before a confined agent's spawn, the worker makes a private (0o700) directory unique to the attempt beneath `scratch` in the worker root (`../../protocol/git.md`, section 2). The parent is worker-local and private, checked for ownership and against links as the root is. There is no external scratch parent.

- `scratch` inside the attempt directory is its agent's working directory, `HOME` and `TMPDIR`.
- On a program source, `program` beside it holds the run's program files, including its instructions and MCP configuration (`smith/docs/design/protocol/programs-claude-code.md`, section 1.1). Granting a common `.runs` directory would expose other runs' files, including secrets; the program's command line can reveal the name of its directory. The worker grants only this attempt's directory.

The unconfined path creates no confinement scratch. In either mode program files belong to the attempt. Cleanup uses the attempt's own resources after its agent exits and its group ends, whatever its end; a failed preparation or spawn leaves no scratch or program files to the next attempt. Startup clears leftover run directories. Nothing in them is saved or trusted.

## 6. Caches

The stock reach has no separate cache grants: neither a host-filled cache, a writable directory keyed by workstream, nor a shared writable cache. The worker creates no such directory and sets no cache variable for confinement. A confined tool can write in the scratch or in workspace directories that are writable; the fence does not make earlier workspace contents trustworthy (section 11).

## 7. The environment

The worker's ordinary agent configuration supplies the environment (`../../protocol/configuration/worker.md`, section 1). A variable such as `PATH` names a location; it grants no access to it. Only at a confined spawn does the worker bind `HOME` and `TMPDIR` to the scratch, set `SMITH_REACH` to tell smith the tree is restricted, set `SHLVL` to 1 so that a Debian bash, which reads the unreadable `/etc/bash.bashrc` at shell level 1 when it takes itself for a remote login, skips it and prints no warning on each command, and, on a program source, set `SMITH_PROGRAM_FILES` to this attempt's program directory. Smith takes the spawn's variables over configured variables of the same name; its own `SMITH_` variables do not reach commands (`smith/docs/design/protocol/agent.md`, section 3). There are no reach-derived toolchain or cache variables. An unconfined spawn has neither these reach bindings nor a private scratch working directory.

## 8. The startup check, and the runs it refuses

On Linux, before admitting work and regardless of the setting, the worker resolves and prepares the stock reach and probes restriction with `Kernel::can_restrict` (`skein/docs/design/runtime/shell-startup.md`, section 1.4). Both worker-hosting binaries, `temper-box` and `temper-worker`, dispatch skein's helper before ordinary startup: the probe spawns a restricted child and reports whether the kernel and any container permit the restriction. Size resources for either mode at every existing place, not from the set of projects confined at startup. No settings edit repeats preparation or the probe.

Ordinary startup failures still refuse startup. A failure only in preparing the stock fence or probing restriction instead records confinement as unavailable with the cause. The program's path is no part of that preparation: a broken program link at startup leaves confinement available, and fails only each attempt that needs the program (section 3). The worker remains available for unconfined work; the fleet does not route by this capability. On receipt of **any** assignment requiring confinement when unavailable, the worker refuses before preparing its workspace, even if it has no workspace or program source. It uses jig's permanent invalid-start refusal, with the reason the fence cannot be enforced (`jig/docs/design/domain/hosts/hub.md`, section 3); not busy, and never an unconfined launch. After readiness, a failure constructing the attempt's reach, a program path that does not resolve among them (section 3), or applying it at spawn is an agent that could not be started (jig's *agent failed*), its detail naming the path. It fails that attempt instead of launching without the fence.

## 9. The start event

At startup the worker's journal says whether it **can confine**, or why not. For a prepared fence it warns by name about each directory on the agents' `PATH` outside the reach. At each agent spawn the line identifies the run, its attempt and its **actual mode**: unconfined, or confined with every granted path and right (workspace entries by name and access). A refusal identifies the attempt and cause; a rule failure names the rule's path and error where available; a program path that does not resolve names the configured path, the path reached and why (section 3). The spawn line's granted paths name the program file this attempt was granted, so a journal shows which version each attempt ran. Smith tells the run what its commands can reach. Neither a startup capability line nor the current project setting reports a running attempt's mode.

## 10. macOS

Skein cannot enforce a reach on macOS (`Unsupported`). The worker reports confinement unavailable; it permanently refuses every confined assignment at entry as in section 8. It still serves unconfined assignments with smith's ordinary tool checks and program permission prompt. There is no automatic downgrade.

## 11. What it leaves

The fence acts on the agent and its children, not on existing workspace contents or other processes. Earlier unconfined work may have written the workspace; an unconfined process still alive has the worker account's access even while a confined attempt runs. Enabling confinement neither cleans those files nor revokes that access, and does not isolate projects from each other.

Landlock at ABI 6 does not protect file metadata or prevent a connection to a socket named by a path. Other processes' command lines are visible in `/proc`; no credential belongs on a command line (`../../draft/confinement.md`, section 6.5). The network is not confined. A program's login stays within its program's reach, including its commands'. A process that leaves its group can outlive the run's stop with its reach intact.

## 12. Testing

Worker worlds exercise both modes on one worker. Keep an unconfined attempt alive across enabling and a confined one across disabling; also hold a start in preparation across each edit. At each spawn check mode, grants, working directory, environment and files, including the workspace access, borrowed objects, stock paths, pinned and supplemental files, scratch and conditional program grants. A confined spawn without its full reach fails the world. The next assignment takes the new mode; old attempts keep and clean up their own resources. The world's machine records the reach requested, without a real kernel (`skein/docs/design/testing/README.md`, section 4).

Supply fence-preparation and probe failures as world inputs. Check that unavailable restriction, including macOS, refuses a mode-only confined assignment before checkout while the same worker starts an unconfined one. With readiness established, fail a reached spawn and check that no unconfined spawn follows. The box and remote channel tests witness the settings-to-assignment route with fakes; the confined box case uses a project run, not a projectless first subscription trial. 

Move the program's link to a new file between two confined attempts on one worker, with no restart: the second attempt is granted the new file and not the old. A broken link, and one leading to a directory or beneath the worker's own directories, fail that attempt alone, naming the path, and the next attempt, with the link repaired, starts.

The Linux process witness runs three consecutive attempts in the same project on the same worker. Start with the project off the list. After the first attempt the deployment owner adds the project with revision-checked settings apply; after the second, removes it. Neither engine nor worker restarts. For each attempt check its worker line and have smith's fake program read the same short, non-secret marker file owned by the test account outside the stock reach: readable, denied, readable. Check that the confined attempt can still build and use git in its writable checkout. A second story gives the program source as a link to a copy of smith's fake program and moves it to another copy between two confined attempts on one worker, neither restarting: the second attempt's line names the new file, and its status check succeeds. Compile the stories during development; exercise them only after landing.

## 13. Later

The worker's own git and job hooks, including a merge job's pre-merge hook (`jobs.md`), run as the worker account, outside this fence. Confining hooks, narrowing the program's commands, network confinement, a cgroup per run and the full view are separate work (`../../draft/confinement.md`, sections 5.3–5.6).
