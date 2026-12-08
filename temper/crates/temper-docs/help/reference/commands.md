# temper's commands

Kind: reference

Every command of temper's binaries, a section each: its usage, what it does, its arguments and its notes. A command two binaries share is written under the first and named under the others.

## temper

temper's TUI, on an engine or in front of a box.

### temper

`temper [ADDRESS]`

Run temper's full-screen terminal client, the TUI, on an engine; temper help tui explains closing and signing out.

- `ADDRESS`: Engine origin, http://HOST:PORT on loopback or https://NAME[:PORT]; defaults to the engine link file's address for this environment, else the TUI's last sign-in address, else http://127.0.0.1:8367.

Needs a terminal on stdin and stdout; without one, bare temper says it has no command. Its sign-in link is pasted on its screen, never given. Its directory is $XDG_STATE_HOME/temper/tui, else ~/.local/state/temper/tui. `/exit` or Ctrl+C closes it without signing out; on the sign-in screen, use Ctrl+C. `q` does not quit.

### temper box

`temper box [ARGUMENT...]`

Run the TUI in front of this build's temper-box, fetching it if needed.

- `ARGUMENT...`: Arguments for temper-box, passed on unchanged.

Finds temper-box beside this executable, then in the cache, then at the download site. A checkout build downloads none: build it with cargo build -p temper-box. In a terminal, runs the TUI in front of the box. Without a terminal, or with --echo steps, runs the box in this process's place. Pass --confine to opt into Linux run confinement for this invocation.

### temper box connect

`temper box connect PROGRAM [--data DATA] [--replace-skill]`

Sign ctl in to a running Box as a deployment owner and install a personal Temper skill.

- `PROGRAM`: claude or codex.

Run after onboarding in a second terminal and keep the Box running. Select its usual data directory (for fake backends, the reported effective data directory). Connect reads no stdin and launches no agent. This sign-in permits owner writes, not just the skill's examples; use manual ctl sign-in with a separately provisioned role for less authority. Rerun to refresh the skill or renew an expired or signed-out sign-in for the same party. See temper help box.

### temper help

`temper help [NAME | pages | --search WORDS...]`

Print this, a page, the pages, or a search.

- `NAME`: A page's name, as the index and the pages give it.
- `WORDS`: Words that a section must hold every one of, case folded: at most 8, each at most 32 bytes.

Reads no directory and no configuration, so it works before temper init. A name that is no page, or a search that matches nothing, exits 1. A search prints at most 20 hits, a line each, NAME: HEADING: LINE, then "and more; narrow the words" when more matched.

### temper ctl

`temper ctl DIR GROUP VERB [ARGUMENT...] [--json]`

`temper ctl DIR me|status|inbox|sign-in|sign-out|link|pending [ARGUMENT...] [--json]`

`temper ctl DIR --call FILE [--json]`

`temper ctl help [GROUP [VERB]]`

`temper ctl skill [--for PROGRAM | --out DIR]`

Act in a deployment as one party, one call a process: the agents' command line. Internal: it may change without notice.

- `DIR`: ctl's private directory for one deployment and one party: its sign-in, its kept requests and the engine's address.
- `GROUP`: A group of tools, a noun of temper's or one of the client's own names; temper ctl help lists them.
- `VERB`: One of the group's tools; temper ctl help GROUP lists them.
- `FILE`: One call as JSON, {"tool": "GROUP VERB", "arguments": {...}}, or - for stdin.
- `PROGRAM`: claude or codex, to write into that program's personal skills folder.

temper ctl help prints how to work through it, then the groups. A call holds one of the engine's streams while it runs, a wait for its whole span; past the engine's bound a call says so. skill writes the skill on stdout, or into the folder of skills named by --for or --out. It opens no deployment directory.

### temper internal fetch-box

`temper internal fetch-box [--cache DIR]`

Find this build's temper-box, fetching it if needed, for temper box. Internal: it may change without notice.

Writes progress lines, then found PATH on stdout; failures on stderr, exit 1. Reads no terminal.

## temper-engine

the deployment's engine, with the owned forge's commands.

### temper-engine serve

`temper-engine serve [DIRECTORIES] [--record]`

Run an engine alone's document until stopped; temper-worker serve runs a worker alone, and temper-box serve runs an engine and its worker in one process.

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.

Its stdout carries only sign-in links, one a line; its stderr, its startup notes and the reason of a failure. A first termination signal settles the engine's forge writes and drains it; a second aborts. Exit 0 after a drained stop, 1 on a refused start or any failure. Refuses a worker alone's document, naming temper-worker serve, or an engine and its worker in one process, naming temper-box serve.

### temper-engine config upgrade

`temper-engine config upgrade [DIRECTORIES]`

print temper.toml at the newest format

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.

Prints the configuration on stdout and any notices on stderr. Writes no files and starts nothing.

### temper-engine versions

`temper-engine versions`

Print levels, store and family versions, wire fingerprints, the host tools' contract floor and version, and bounds.

Each entry takes one line. Reads no configuration and no store.

### temper-engine upgrade --check

`temper-engine upgrade --check [DIRECTORIES] DIRECTORY`

Rehearses an upgrade over a copy; switches nothing.

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.
- `DIRECTORY`: A stopped deployment's data directory, a checkpoint of a serving deployment, or a copy of one; never written.

Uses the configuration serve would read and a scratch copy under the cache directory; removes a rehearsal's scratch left behind there. Reports the jobs it ran, restores, elapsed time and whether workers may stay. Names a start it refuses, including each setting out of its numbers. What follows the switch is not rehearsed. Exit 0 when its jobs and restores pass, 1 when a start would be refused.

### temper-engine upgrade --workers

`temper-engine upgrade --workers [DIRECTORIES] DIRECTORY`

Judges the workers alone over links and small copies; switches nothing.

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.
- `DIRECTORY`: A stopped deployment's data directory, a checkpoint of a serving deployment, or a copy of one; never written.

Uses the configuration serve would read and a scratch of links and small copies under the cache directory; removes a rehearsal's scratch left behind there. Recovers the maps without task logs and prints only the workers' verdict, with no record decoded, level checked, plan, job or restore run. Exit 0 for yes, no or unknown; 1 on an opening refusal. Takes DIRECTORY's lock, never the serving deployment's when reading a checkpoint; writes nothing under --data before the rehearsal.

### temper-engine upgrade --back

`temper-engine upgrade --back [DIRECTORIES]`

Makes the previous generation active again, before the upgraded one's first commit.

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.

Stop the deployment first, then start the old binary after going back. Past the upgraded generation's first commit, going back is restoring a backup.

### temper-engine checkpoint

`temper-engine checkpoint [DIRECTORIES]`

`temper-engine checkpoint --hold NAME [DIRECTORIES] -- COMMAND [ARGUMENT...]`

`temper-engine checkpoint --remove NAME [DIRECTORIES]`

takes a checkpoint of the stopped deployment; --hold runs a command under one's lock, --remove removes one

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.
- `NAME`: A checkpoint name: 20 decimal digits, a hyphen and 16 hexadecimal digits.
- `COMMAND [ARGUMENT...]`: The child command and its arguments, only with --hold and after --.

--hold and --remove exclude each other. Uses the configuration serve reads. Taking one requires a stopped deployment; holding or removing one also works while it serves. --hold inherits the working directory and environment, sets TEMPER_CHECKPOINT to the checkpoint's absolute directory, and holds its lock until the child is closed. Exit 0 on success, 1 on refusal, 2 for invalid arguments; --hold exits as its child did, 128 plus its terminating signal, or 127 when the command cannot run.

### temper-engine restore

`temper-engine restore NAME [DIRECTORIES]`

restores a checkpoint over the stopped deployment, after a safety checkpoint of it

- `NAME`: A checkpoint name: 20 decimal digits, a hyphen and 16 hexadecimal digits.
- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.

Uses the configuration serve reads. Stop the deployment first. The state before restoring is kept as a safety checkpoint; restore that checkpoint to bring it back. Exit 0 on success, 1 on refusal, 2 for invalid arguments.

### temper-engine help

`temper-engine help [NAME | pages | --search WORDS...]`

As temper help, above.

### temper-engine forge fetch

`temper-engine forge fetch [DIRECTORIES] FORGE`

Download an owned forge's Forgejo and runner binaries into the cache. Internal: it may change without notice.

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.
- `FORGE`: A forge's number in the configuration.

Fetches only the binaries the forge's setup gives as "fetched", at temper's pinned versions, for amd64 or arm64; another machine is refused, naming its architecture. It says how far each binary has gone on its stdout, a line at each percent. Reads the forge's immutable setup file in its data directory.

### temper-engine forge prepare

`temper-engine forge prepare [DIRECTORIES] FORGE [--listen ADDR --person LOGIN EMAIL] [SETUP FLAGS]`

Prepare an owned forge before its Forgejo first runs. Internal: it may change without notice.

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.
- `FORGE`: A forge's number in the configuration.

The first prepare writes the immutable setup file. Required: --listen ADDR --person LOGIN EMAIL. Optional: --remote URL, --public ORIGIN, --forgejo PATH (default fetched), --runner-label LABEL (repeatable; enables a runner), --runner-binary PATH (default fetched), --runner-capacity N (default 1), --runner-path PATH (default /usr/local/bin:/usr/bin:/bin), --sign-in CLIENT. Later flags must equal the file; with none it is read.

### temper-engine forge run

`temper-engine forge run [DIRECTORIES] FORGE forgejo|runner`

Run an owned forge's Forgejo or its runner. Internal: it may change without notice.

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.
- `FORGE`: A forge's number in the configuration.

Checks the binary and the preparation, and takes the forge's lock, first. Run alone, it replaces itself by the program, whose exit status is then its own; given the forge's listener, as the box gives it, it runs the program as its child. Reads the forge's immutable setup file in its data directory.

### temper-engine forge sign-in

`temper-engine forge sign-in [DIRECTORIES] FORGE`

Make what people need to sign in to temper through a Forgejo, and print the Forgejo command that registers temper. Internal: it may change without notice.

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.
- `FORGE`: A forge's number in the configuration.

For a Forgejo of [[sign_in.forges]], on temper's host, before temper-engine serve. Writes the provider's key and the forge's client secret where they are missing, private, and leaves any already there; prints Forgejo's add-oauth command, never running it.

### temper-engine forge source

`temper-engine forge source [DIRECTORIES] FORGE`

Add the box’s public temper sign-in source to its owned Forgejo. Internal: it may change without notice.

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.
- `FORGE`: A forge's number in the configuration.

Lists the sources and adds temper when absent, under the setup deadline. Prints source added or source failed WHY and exits 0 either way: a failure keeps the box running with plain links.

### temper-engine forge remove

`temper-engine forge remove [DIRECTORIES] FORGE`

Remove a stopped box slot's forge directory, keeping the cache. Internal: it may change without notice.

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.
- `FORGE`: A forge's number in the configuration.

Reads the slot's kind from box/groups/FORGE and refuses a directory outside data or in the cache.

### temper-engine internal forge-child

`temper-engine internal forge-child --parent PID --signal kill|terminate -- PROGRAM ARGS...`

Run an owned forge's program, sent SIGNAL when its parent PID ends. Internal: it may change without notice.

- `PID`: The process whose end ends the program.
- `PROGRAM`: The program to run, with its ARGS.

## temper-worker

the deployment's worker: a worker alone, and its programs' sign-in.

### temper-worker serve

`temper-worker serve [DIRECTORIES]`

Run a worker alone's document until stopped; temper-engine serve runs an engine alone, and the box's temper-box serve runs an engine and its worker in one process.

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.

Its stderr carries its startup notes, its linked and lost lines and the reason of a failure. A first termination signal runs its worker's ending; a second aborts. Exit 0 after its ending, 1 on a refused start or any failure. Refuses an engine alone's document, naming temper-engine serve, or an engine and its worker in one process, naming the box's temper-box serve.

### temper-worker config upgrade

`temper-worker config upgrade [DIRECTORIES]`

As temper-engine config upgrade, above.

### temper-worker program-login

`temper-worker program-login [DIRECTORIES] NAME`

Sign a program source in on this host, through the program's own sign-in.

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.
- `NAME`: The program source's name: 1 to 32 of a to z, 0 to 9 and -.

Checks the configuration and the agent's, makes the source's directory, then replaces itself by the program's sign-in, whose exit status is then its own. The engine need not run.

### temper-worker help

`temper-worker help [NAME | pages | --search WORDS...]`

As temper help, above.

## temper-agent

the deployment's agent, which its worker runs for each run.

### temper-agent help

`temper-agent help [NAME | pages | --search WORDS...]`

As temper help, above.

### temper-agent

`temper-agent AGENT.json`

Run one agent for a worker's run, on smith's agent configuration. Internal: it may change without notice.

- `AGENT.json`: The agent's configuration, written and pinned under the worker's root.

### temper-agent --list

`temper-agent --list AGENT.json`

Read one endpoint's model list, on smith's agent configuration. Internal: it may change without notice.

- `AGENT.json`: The agent's configuration, written and pinned under the worker's root.

### temper-agent --mcp-relay

`temper-agent --mcp-relay 127.0.0.1:PORT`

Relay a program's MCP connection to its agent. Internal: it may change without notice.

- `PORT`: The agent's relay listener on loopback; the secret is in SMITH_MCP_SECRET.

### temper-agent --program-child

`temper-agent --program-child PARENT PROGRAM ARGUMENTS...`

Run a program as the agent's child, which ends with its parent. Internal: it may change without notice.

- `PARENT`: The agent's process id.
- `PROGRAM`: The program's path, with its ARGUMENTS.

### run as claude

`claude ARGS...`

Run the Claude Code launcher with its delegated arguments. Internal: it may change without notice.

## temper-box

temper on this machine, as one box.

### temper-box

`temper-box [--config DIR] [--data DIR] [--cache DIR] [--echo none|steps] [--record] [--confine]`

Run a deployment as one box: the setup steps of each forge it sets up, then temper-box serve, each a child process.

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.

Without --front, the box runs with no TUI, in a terminal or not. With --front, its local link goes to fd 3, its lines to fd 4 and stdin's end stops it; it writes nothing on its terminal. Steps run in order, each restarted when it exits until it has exited too often within its window, when the box gives up, stops the others and exits 1; they stop in reverse order. Its stdout is its sign-in links, each line whole; its stderr, the block's other lines and errors, and what --echo chooses; the box and each step log under the data directory.

### temper-box init

`temper-box init [DIRECTORIES]`

Write a deployment that starts, with temper's default configuration, into the three directories.

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.

Init reserves loopback 8367 for clients and 8371 for webhooks, using kernel ports when taken. The file keeps those addresses, not LLM providers or the scripted model's port. `--box` prepares playground directories and its git launcher. At start the box chooses the scripted listener: 8370 when free, else the kernel's; forges choose their places at setup. Worker figures come from the engine; init writes no agent configuration.

To choose ports for another box, keep the first running and give init separate empty configuration, data and cache directories; no port flag or coordinated edits. See temper help box, step 1.

Saved addresses are fixed; later starts reuse them or refuse an occupied address. Separate `temper-box init` closes its reservations on exit. On empty directories `temper-box` runs init itself and keeps both reservations through startup, avoiding a selection/startup gap.

Refused unchanged if the configuration directory holds a current or former configuration file.

### temper-box serve

`temper-box serve [DIRECTORIES] [--record] [--confine]`

Run the engine and its worker in one process until stopped.

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.

Its stdout carries only sign-in links, one a line; its stderr, its startup notes and the reason of a failure. A first termination signal settles the engine's forge writes and drains it; a second aborts. Exit 0 after a drained stop, 1 on a refused start or any failure.

### temper-box config upgrade

`temper-box config upgrade [DIRECTORIES]`

As temper-engine config upgrade, above.

### temper-box program-login

`temper-box program-login [DIRECTORIES] NAME`

As temper-worker program-login, above.

### temper-box help

`temper-box help [NAME | pages | --search WORDS...]`

As temper help, above.

### temper-box versions

`temper-box versions`

As temper-engine versions, above.

### temper-box upgrade --check

`temper-box upgrade --check [DIRECTORIES] DIRECTORY`

As temper-engine upgrade --check, above.

### temper-box upgrade --workers

`temper-box upgrade --workers [DIRECTORIES] DIRECTORY`

As temper-engine upgrade --workers, above.

### temper-box upgrade --back

`temper-box upgrade --back [DIRECTORIES]`

As temper-engine upgrade --back, above.

### temper-box checkpoint

`temper-box checkpoint [DIRECTORIES]`

`temper-box checkpoint --hold NAME [DIRECTORIES] -- COMMAND [ARGUMENT...]`

`temper-box checkpoint --remove NAME [DIRECTORIES]`

As temper-engine checkpoint, above.

### temper-box restore

`temper-box restore NAME [DIRECTORIES]`

As temper-engine restore, above.

### temper-box forge fetch

`temper-box forge fetch [DIRECTORIES] FORGE`

As temper-engine forge fetch, above.

### temper-box forge prepare

`temper-box forge prepare [DIRECTORIES] FORGE [--listen ADDR --person LOGIN EMAIL] [SETUP FLAGS]`

As temper-engine forge prepare, above.

### temper-box forge run

`temper-box forge run [DIRECTORIES] FORGE forgejo|runner`

As temper-engine forge run, above.

### temper-box forge remove

`temper-box forge remove [DIRECTORIES] FORGE`

As temper-engine forge remove, above.

### temper-box forge source

`temper-box forge source [DIRECTORIES] FORGE`

As temper-engine forge source, above.

### temper-box forge sign-in

`temper-box forge sign-in [DIRECTORIES] FORGE`

As temper-engine forge sign-in, above.

### temper-box ctl

`temper-box ctl DIR GROUP VERB [ARGUMENT...] [--json]`

`temper-box ctl DIR me|status|inbox|sign-in|sign-out|link|pending [ARGUMENT...] [--json]`

`temper-box ctl DIR --call FILE [--json]`

`temper-box ctl help [GROUP [VERB]]`

`temper-box ctl skill [--for PROGRAM | --out DIR]`

As temper ctl, above.

### temper-box open

`temper-box open DIR LINK_OR_ADDRESS`

Open a person's terminal client on a deployment. Internal: it may change without notice.

- `DIR`: The client's private directory, never one that ctl uses.
- `LINK_OR_ADDRESS`: A sign-in link temper serve printed, or the address of an engine the directory is signed in to.

For people; an agent works through temper ctl.

### temper-box internal agent

`temper-box internal agent AGENT.json`

Run one agent for a worker's run, on smith's agent configuration. Internal: it may change without notice.

- `AGENT.json`: The agent's configuration, written and pinned under the worker's root.

### temper-box internal agent-list

`temper-box internal agent-list AGENT.json`

Read one endpoint's model list, on smith's agent configuration. Internal: it may change without notice.

- `AGENT.json`: The agent's configuration, written and pinned under the worker's root.

### temper-box internal serve

`temper-box internal serve [DIRECTORIES] --box [--record] [--confine]`

Run temper-box serve as the box's step, on the listeners and the pipe the box gives it. Internal: it may change without notice.

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.

### temper-box internal forge-child

`temper-box internal forge-child --parent PID --signal kill|terminate -- PROGRAM ARGS...`

As temper-engine internal forge-child, above.

### temper-box internal fetch-ripgrep

`temper-box internal fetch-ripgrep [DIRECTORIES]`

Fetch the box's pinned ripgrep into its cache. Internal: it may change without notice.

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.

### temper-box fake llm

`temper-box fake llm [DIRECTORIES] [--ready PREFIX] [--seed N] [--observations FILE] [--strict]`

`temper-box fake llm --document FILE [--ready PREFIX] [--seed N] [--observations FILE] [--scripts SCRIPTS] [--strict]`

Serve a fake LLM provider: the demo's, from the configuration, or one from a JSON document. Internal: it may change without notice.

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.

### temper-box fake forge

`temper-box fake forge [DIRECTORIES] FORGE [--ready PREFIX] [--seed N] [--observations FILE] [--state STATE]`

`temper-box fake forge --document FILE [--ready PREFIX] [--seed N] [--observations FILE] [--state STATE]`

Serve a fake forge: forge FORGE of the configuration, or one from a JSON document. Internal: it may change without notice.

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.
- `FORGE`: A forge's number in the configuration.

### temper-box fake forge check

`temper-box fake forge check [DIRECTORIES] FORGE OBSERVATIONS STORE`

Judge a fake forge's observations against a stopped deployment's store. Internal: it may change without notice.

- `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.
- `FORGE`: A forge's number in the configuration.
- `OBSERVATIONS`: The observations file the fake forge wrote.
- `STORE`: A copy of the deployment's store.

### temper-box fake oauth

`temper-box fake oauth --document FILE [--ready PREFIX] [--seed N]`

Serve a fake OAuth issuer from a JSON document. Internal: it may change without notice.

### temper-box fake git

`temper-box fake git ARGS...`

Run temper's fake git with git's arguments, as the demo's git does. Internal: it may change without notice.

### run as git

`git ARGS...`

Run temper's fake git with git's arguments, as the demo's git does. Internal: it may change without notice.

### run as claude

`claude ARGS...`

As temper-agent's run as claude, above.

### temper-box --mcp-relay

`temper-box --mcp-relay 127.0.0.1:PORT`

As temper-agent --mcp-relay, above.

### temper-box --program-child

`temper-box --program-child PARENT PROGRAM ARGUMENTS...`

As temper-agent --program-child, above.

### temper-box --list internal agent-list

`temper-box --list internal agent-list AGENT.json`

Read one endpoint's model list, on smith's agent configuration. Internal: it may change without notice.
