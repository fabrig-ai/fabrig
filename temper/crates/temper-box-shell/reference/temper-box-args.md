# temper-box: arguments

Generated from temper-box's table (`skein/docs/design/runtime/shell-table.md`, 1.3): a test checks it byte for byte, and the tree's rewrite switch rewrites it.

## Public

### `temper-box`

- **Set:** public
- **Forms:** `[--config DIR] [--data DIR] [--cache DIR] [--echo none|steps] [--record] [--confine]`
- Run a deployment as one box: the setup steps of each forge it sets up, then temper-box serve, each a child process.
- **Arguments:** `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.
- **Flags:** `--config CONFIG`, `--data DATA`, `--cache CACHE`, `--echo none|steps`, `--record`, `--confine`
- **Notes:** Without --front, the box runs with no TUI, in a terminal or not. With --front, its local link goes to fd 3, its lines to fd 4 and stdin's end stops it; it writes nothing on its terminal. Steps run in order, each restarted when it exits until it has exited too often within its window, when the box gives up, stops the others and exits 1; they stop in reverse order. Its stdout is its sign-in links, each line whole; its stderr, the block's other lines and errors, and what --echo chooses; the box and each step log under the data directory.

### `temper-box init`

- **Set:** public
- **Forms:** `[DIRECTORIES]`
- Write a deployment that starts, with temper's default configuration, into the three directories.
- **Arguments:** `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.
- **Flags:** `--config CONFIG`, `--data DATA`, `--cache CACHE`
- **Notes:** Init reserves loopback 8367 for clients and 8371 for webhooks, using kernel ports when taken. The file keeps those addresses, not LLM providers or the scripted model's port. `--box` prepares playground directories and its git launcher. At start the box chooses the scripted listener: 8370 when free, else the kernel's; forges choose their places at setup. Worker figures come from the engine; init writes no agent configuration.

To choose ports for another box, keep the first running and give init separate empty configuration, data and cache directories; no port flag or coordinated edits. See temper help box, step 1.

Saved addresses are fixed; later starts reuse them or refuse an occupied address. Separate `temper-box init` closes its reservations on exit. On empty directories `temper-box` runs init itself and keeps both reservations through startup, avoiding a selection/startup gap.

Refused unchanged if the configuration directory holds a current or former configuration file.

### `temper-box serve`

- **Set:** public
- **Forms:** `[DIRECTORIES] [--record] [--confine]`
- Run the engine and its worker in one process until stopped.
- **Arguments:** `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.
- **Flags:** `--config CONFIG`, `--data DATA`, `--cache CACHE`, `--record`, `--confine`
- **Notes:** Its stdout carries only sign-in links, one a line; its stderr, its startup notes and the reason of a failure. A first termination signal settles the engine's forge writes and drains it; a second aborts. Exit 0 after a drained stop, 1 on a refused start or any failure.

### `temper-box config upgrade`

- **Set:** public
- **Forms:** `[DIRECTORIES]`
- print temper.toml at the newest format
- **Arguments:** `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.
- **Flags:** `--config CONFIG`, `--data DATA`, `--cache CACHE`
- **Notes:** Prints the configuration on stdout and any notices on stderr. Writes no files and starts nothing.

### `temper-box program-login`

- **Set:** public
- **Forms:** `[DIRECTORIES] NAME`
- Sign a program source in on this host, through the program's own sign-in.
- **Arguments:** `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.; `NAME`: The program source's name: 1 to 32 of a to z, 0 to 9 and -.
- **Flags:** `--config CONFIG`, `--data DATA`, `--cache CACHE`
- **Notes:** Checks the configuration and the agent's, makes the source's directory, then replaces itself by the program's sign-in, whose exit status is then its own. The engine need not run.

### `temper-box help`

- **Set:** public
- **Forms:** `[NAME | pages | --search WORDS...]`
- Print this, a page, the pages, or a search.
- **Arguments:** `NAME`: A page's name, as the index and the pages give it.; `WORDS`: Words that a section must hold every one of, case folded: at most 8, each at most 32 bytes.
- **Notes:** Reads no directory and no configuration, so it works before temper init. A name that is no page, or a search that matches nothing, exits 1. A search prints at most 20 hits, a line each, NAME: HEADING: LINE, then "and more; narrow the words" when more matched.

### `temper-box versions`

- **Set:** public
- **Forms:** ``
- Print levels, store and family versions, wire fingerprints, the host tools' contract floor and version, and bounds.
- **Notes:** Each entry takes one line. Reads no configuration and no store.

### `temper-box upgrade --check`

- **Set:** public
- **Forms:** `[DIRECTORIES] DIRECTORY`
- Rehearses an upgrade over a copy; switches nothing.
- **Arguments:** `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.; `DIRECTORY`: A stopped deployment's data directory, a checkpoint of a serving deployment, or a copy of one; never written.
- **Flags:** `--config CONFIG`, `--data DATA`, `--cache CACHE`
- **Notes:** Uses the configuration serve would read and a scratch copy under the cache directory; removes a rehearsal's scratch left behind there. Reports the jobs it ran, restores, elapsed time and whether workers may stay. Names a start it refuses, including each setting out of its numbers. What follows the switch is not rehearsed. Exit 0 when its jobs and restores pass, 1 when a start would be refused.

### `temper-box upgrade --workers`

- **Set:** public
- **Forms:** `[DIRECTORIES] DIRECTORY`
- Judges the workers alone over links and small copies; switches nothing.
- **Arguments:** `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.; `DIRECTORY`: A stopped deployment's data directory, a checkpoint of a serving deployment, or a copy of one; never written.
- **Flags:** `--config CONFIG`, `--data DATA`, `--cache CACHE`
- **Notes:** Uses the configuration serve would read and a scratch of links and small copies under the cache directory; removes a rehearsal's scratch left behind there. Recovers the maps without task logs and prints only the workers' verdict, with no record decoded, level checked, plan, job or restore run. Exit 0 for yes, no or unknown; 1 on an opening refusal. Takes DIRECTORY's lock, never the serving deployment's when reading a checkpoint; writes nothing under --data before the rehearsal.

### `temper-box upgrade --back`

- **Set:** public
- **Forms:** `[DIRECTORIES]`
- Makes the previous generation active again, before the upgraded one's first commit.
- **Arguments:** `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.
- **Flags:** `--config CONFIG`, `--data DATA`, `--cache CACHE`
- **Notes:** Stop the deployment first, then start the old binary after going back. Past the upgraded generation's first commit, going back is restoring a backup.

### `temper-box checkpoint`

- **Set:** public
- **Forms:** `[DIRECTORIES]`, `--hold NAME [DIRECTORIES] -- COMMAND [ARGUMENT...]`, `--remove NAME [DIRECTORIES]`
- takes a checkpoint of the stopped deployment; --hold runs a command under one's lock, --remove removes one
- **Arguments:** `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.; `NAME`: A checkpoint name: 20 decimal digits, a hyphen and 16 hexadecimal digits.; `COMMAND [ARGUMENT...]`: The child command and its arguments, only with --hold and after --.
- **Flags:** `--config CONFIG`, `--data DATA`, `--cache CACHE`
- **Notes:** --hold and --remove exclude each other. Uses the configuration serve reads. Taking one requires a stopped deployment; holding or removing one also works while it serves. --hold inherits the working directory and environment, sets TEMPER_CHECKPOINT to the checkpoint's absolute directory, and holds its lock until the child is closed. Exit 0 on success, 1 on refusal, 2 for invalid arguments; --hold exits as its child did, 128 plus its terminating signal, or 127 when the command cannot run.

### `temper-box restore`

- **Set:** public
- **Forms:** `NAME [DIRECTORIES]`
- restores a checkpoint over the stopped deployment, after a safety checkpoint of it
- **Arguments:** `NAME`: A checkpoint name: 20 decimal digits, a hyphen and 16 hexadecimal digits.; `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.
- **Flags:** `--config CONFIG`, `--data DATA`, `--cache CACHE`
- **Notes:** Uses the configuration serve reads. Stop the deployment first. The state before restoring is kept as a safety checkpoint; restore that checkpoint to bring it back. Exit 0 on success, 1 on refusal, 2 for invalid arguments.

### `--config CONFIG`

- **Set:** public
- **Default:** $XDG_CONFIG_HOME/temper
- **Twin:** `TEMPER_CONFIG`
- Configuration files.

### `--data DATA`

- **Set:** public
- **Default:** $XDG_DATA_HOME/temper
- **Twin:** `TEMPER_DATA`
- The deployment's data and secrets.

### `--cache CACHE`

- **Set:** public
- **Default:** $XDG_CACHE_HOME/temper
- **Twin:** `TEMPER_CACHE`
- Binaries that can be fetched again.

### `--echo none|steps`

- **Set:** public
- **Default:** none
- Show errors and a failed step's log, or every step's lines too.

### `--record`

- **Set:** public
- Have every page served record a journey in its browser, saved by Alt+Shift+S.

### `--confine`

- **Set:** public
- Confine this invocation's runs on Linux.
- **Notes:** Uses the worker's configured reach paths or the stock ones. Overrides reach.unconfined without changing the configuration file. macOS does not confine commands.

## Internal

### `temper-box forge fetch`

- **Set:** internal
- **Forms:** `[DIRECTORIES] FORGE`
- Download an owned forge's Forgejo and runner binaries into the cache.
- **Arguments:** `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.; `FORGE`: A forge's number in the configuration.
- **Notes:** Fetches only the binaries the forge's setup gives as "fetched", at temper's pinned versions, for amd64 or arm64; another machine is refused, naming its architecture. It says how far each binary has gone on its stdout, a line at each percent. Reads the forge's immutable setup file in its data directory.

### `temper-box forge prepare`

- **Set:** internal
- **Forms:** `[DIRECTORIES] FORGE [--listen ADDR --person LOGIN EMAIL] [SETUP FLAGS]`
- Prepare an owned forge before its Forgejo first runs.
- **Arguments:** `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.; `FORGE`: A forge's number in the configuration.
- **Notes:** The first prepare writes the immutable setup file. Required: --listen ADDR --person LOGIN EMAIL. Optional: --remote URL, --public ORIGIN, --forgejo PATH (default fetched), --runner-label LABEL (repeatable; enables a runner), --runner-binary PATH (default fetched), --runner-capacity N (default 1), --runner-path PATH (default /usr/local/bin:/usr/bin:/bin), --sign-in CLIENT. Later flags must equal the file; with none it is read.

### `temper-box forge run`

- **Set:** internal
- **Forms:** `[DIRECTORIES] FORGE forgejo|runner`
- Run an owned forge's Forgejo or its runner.
- **Arguments:** `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.; `FORGE`: A forge's number in the configuration.
- **Notes:** Checks the binary and the preparation, and takes the forge's lock, first. Run alone, it replaces itself by the program, whose exit status is then its own; given the forge's listener, as the box gives it, it runs the program as its child. Reads the forge's immutable setup file in its data directory.

### `temper-box forge remove`

- **Set:** internal
- **Forms:** `[DIRECTORIES] FORGE`
- Remove a stopped box slot's forge directory, keeping the cache.
- **Arguments:** `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.; `FORGE`: A forge's number in the configuration.
- **Notes:** Reads the slot's kind from box/groups/FORGE and refuses a directory outside data or in the cache.

### `temper-box forge source`

- **Set:** internal
- **Forms:** `[DIRECTORIES] FORGE`
- Add the box’s public temper sign-in source to its owned Forgejo.
- **Arguments:** `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.; `FORGE`: A forge's number in the configuration.
- **Notes:** Lists the sources and adds temper when absent, under the setup deadline. Prints source added or source failed WHY and exits 0 either way: a failure keeps the box running with plain links.

### `temper-box forge sign-in`

- **Set:** internal
- **Forms:** `[DIRECTORIES] FORGE`
- Make what people need to sign in to temper through a Forgejo, and print the Forgejo command that registers temper.
- **Arguments:** `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.; `FORGE`: A forge's number in the configuration.
- **Notes:** For a Forgejo of [[sign_in.forges]], on temper's host, before temper-engine serve. Writes the provider's key and the forge's client secret where they are missing, private, and leaves any already there; prints Forgejo's add-oauth command, never running it.

### `temper-box ctl`

- **Set:** internal
- **Forms:** `DIR GROUP VERB [ARGUMENT...] [--json]`, `DIR me|status|inbox|sign-in|sign-out|link|pending [ARGUMENT...] [--json]`, `DIR --call FILE [--json]`, `help [GROUP [VERB]]`, `skill [--for PROGRAM | --out DIR]`
- Act in a deployment as one party, one call a process: the agents' command line.
- **Arguments:** `DIR`: ctl's private directory for one deployment and one party: its sign-in, its kept requests and the engine's address.; `GROUP`: A group of tools, a noun of temper's or one of the client's own names; temper ctl help lists them.; `VERB`: One of the group's tools; temper ctl help GROUP lists them.; `FILE`: One call as JSON, {"tool": "GROUP VERB", "arguments": {...}}, or - for stdin.; `PROGRAM`: claude or codex, to write into that program's personal skills folder.
- **Notes:** temper ctl help prints how to work through it, then the groups. A call holds one of the engine's streams while it runs, a wait for its whole span; past the engine's bound a call says so. skill writes the skill on stdout, or into the folder of skills named by --for or --out. It opens no deployment directory.

### `temper-box open`

- **Set:** internal
- **Forms:** `DIR LINK_OR_ADDRESS`
- Open a person's terminal client on a deployment.
- **Arguments:** `DIR`: The client's private directory, never one that ctl uses.; `LINK_OR_ADDRESS`: A sign-in link temper serve printed, or the address of an engine the directory is signed in to.
- **Notes:** For people; an agent works through temper ctl.

### `temper-box internal agent`

- **Set:** internal
- **Forms:** `AGENT.json`
- Run one agent for a worker's run, on smith's agent configuration.
- **Arguments:** `AGENT.json`: The agent's configuration, written and pinned under the worker's root.

### `temper-box internal agent-list`

- **Set:** internal
- **Forms:** `AGENT.json`
- Read one endpoint's model list, on smith's agent configuration.
- **Arguments:** `AGENT.json`: The agent's configuration, written and pinned under the worker's root.

### `temper-box internal serve`

- **Set:** internal
- **Forms:** `[DIRECTORIES] --box [--record] [--confine]`
- Run temper-box serve as the box's step, on the listeners and the pipe the box gives it.
- **Arguments:** `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.
- **Flags:** `--box`

### `temper-box internal forge-child`

- **Set:** internal
- **Forms:** `--parent PID --signal kill|terminate -- PROGRAM ARGS...`
- Run an owned forge's program, sent SIGNAL when its parent PID ends.
- **Arguments:** `PID`: The process whose end ends the program.; `PROGRAM`: The program to run, with its ARGS.

### `temper-box internal fetch-ripgrep`

- **Set:** internal
- **Forms:** `[DIRECTORIES]`
- Fetch the box's pinned ripgrep into its cache.
- **Arguments:** `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.

### `temper-box fake llm`

- **Set:** internal
- **Forms:** `[DIRECTORIES] [--ready PREFIX] [--seed N] [--observations FILE] [--strict]`, `--document FILE [--ready PREFIX] [--seed N] [--observations FILE] [--scripts SCRIPTS] [--strict]`
- Serve a fake LLM provider: the demo's, from the configuration, or one from a JSON document.
- **Arguments:** `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.
- **Flags:** `--document FILE`, `--ready PREFIX`, `--seed N`, `--observations FILE`, `--scripts SCRIPTS`, `--strict`

### `temper-box fake forge`

- **Set:** internal
- **Forms:** `[DIRECTORIES] FORGE [--ready PREFIX] [--seed N] [--observations FILE] [--state STATE]`, `--document FILE [--ready PREFIX] [--seed N] [--observations FILE] [--state STATE]`
- Serve a fake forge: forge FORGE of the configuration, or one from a JSON document.
- **Arguments:** `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.; `FORGE`: A forge's number in the configuration.
- **Flags:** `--document FILE`, `--ready PREFIX`, `--seed N`, `--observations FILE`, `--state STATE`

### `temper-box fake forge check`

- **Set:** internal
- **Forms:** `[DIRECTORIES] FORGE OBSERVATIONS STORE`
- Judge a fake forge's observations against a stopped deployment's store.
- **Arguments:** `DIRECTORIES`: [--config CONFIG] [--data DATA] [--cache CACHE], anywhere among the arguments: the deployment's configuration, data and cache directories, each from its flag, else its variable, else its default.; `FORGE`: A forge's number in the configuration.; `OBSERVATIONS`: The observations file the fake forge wrote.; `STORE`: A copy of the deployment's store.

### `temper-box fake oauth`

- **Set:** internal
- **Forms:** `--document FILE [--ready PREFIX] [--seed N]`
- Serve a fake OAuth issuer from a JSON document.
- **Flags:** `--document FILE`, `--ready PREFIX`, `--seed N`

### `temper-box fake git`

- **Set:** internal
- **Forms:** `ARGS...`
- Run temper's fake git with git's arguments, as the demo's git does.

### run as `git`

- **Set:** internal
- **Forms:** `ARGS...`
- Run temper's fake git with git's arguments, as the demo's git does.

### run as `claude`

- **Set:** internal
- **Forms:** `ARGS...`
- Run the Claude Code launcher with its delegated arguments.

### `temper-box --mcp-relay`

- **Set:** internal
- **Forms:** `127.0.0.1:PORT`
- Relay a program's MCP connection to its agent.
- **Arguments:** `PORT`: The agent's relay listener on loopback; the secret is in SMITH_MCP_SECRET.

### `temper-box --program-child`

- **Set:** internal
- **Forms:** `PARENT PROGRAM ARGUMENTS...`
- Run a program as the agent's child, which ends with its parent.
- **Arguments:** `PARENT`: The agent's process id.; `PROGRAM`: The program's path, with its ARGUMENTS.

### `temper-box --list internal agent-list`

- **Set:** internal
- **Forms:** `AGENT.json`
- Read one endpoint's model list, on smith's agent configuration.

### `--bundle BUNDLE`

- **Set:** internal
- The web client's bundle directory; a relative path is taken from the working directory.
- **Notes:** Requires --fake-backends; absent, use the configured bundle.

### `--scripts FILE`

- **Set:** internal
- A JSON script file; repeat to join in order, relative to the working directory.
- **Notes:** Requires --fake-backends; replaces generated model scripts for this start.

### `--fake-backends`

- **Set:** internal
- Run against temper's fake LLM provider, forge and OAuth issuer.
- **Notes:** An isolated deployment under DATA/box/fake-backends, sharing the cache.

### `--strict`

- **Set:** internal
- Fail a model turn no script answers.
- **Notes:** Requires --fake-backends.

### `--front`

- **Set:** internal
- Run as temper box's child, on its parent's pipes.

### `--box`

- **Set:** internal
- Also write the box's parts: the welcome, the owned Forgejo and the playground.

### `--document FILE`

- **Set:** internal
- The fake LLM's JSON document.

### `--ready PREFIX`

- **Set:** internal
- Print PREFIX and the bound address once.

### `--seed N`

- **Set:** internal
- **Default:** 0
- The domain and credential seed, a decimal u64.

### `--observations FILE`

- **Set:** internal
- Create the LLM's JSON lines query stream.

### `--state STATE`

- **Set:** internal
- Keep the forge's state across orderly stops.
- **Notes:** A present file must be this user's private single-link regular file. A refused image leaves it unchanged.
