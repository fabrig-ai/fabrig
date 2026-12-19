# The box

## Purpose

`temper box` runs a whole deployment on one machine from one binary:
temper's service, an owned Forgejo and its runner when the person sets
one up, and the playground's fakes. It is what temper's first milestone
is set up on and what CI checks it on. It serves the person at a
terminal, and the forge setup ([the setup's map](../README.md)), whose
commands it runs as its steps.

## Ideas

- **Wiring only.** `temper-box` runs the steps a configuration gives,
  each a command of the same binary started as a child with the three
  directories as absolute flags; it names no Forgejo request, reads no
  store and holds no forge of its own.
- **Steps:** *once* (exits 0 before the next starts), *long* (runs
  until stopped) and *link* (handed the previous step's first line).
  `temper-box internal serve --box` is the last long step.
- **Kinds, not forges.** One group per kind: the owned kind's (fetch,
  prepare, Forgejo, its runner, the sign-in source) and the fake kind's
  (the fake LLM, a fake forge's preparation, the fake forge). A group is
  dormant until serve asks for it for a forge; then it runs for that
  forge alone, at most one group of each kind, from the forge's setup
  file ([setup-file.md](../setup-file.md)).
- **The pipe:** two pipes between serve and the box, one line per ask or
  answer: serve asks `start`, `stop` or `remove` for a forge; the box
  answers with the step under way, a fetch's progress, `started`,
  `failed`, `stopped` or `removed`. One ask at a time; others are
  answered busy. Each started group leaves a record under `box/` so a
  later start runs it again.
- **Listeners first, link first.** The box binds the deployment's
  listeners before any step and hands them to serve by descriptor, so
  a browser's early connection waits in the backlog. It draws the first
  sign-in link's secret itself, prints the sign-in block at once and
  hands the secret to serve's first start on its standard input.
- **A quiet terminal.** The terminal holds the sign-in block, fresh
  links and errors; everything else goes to `box.log` and one log per
  step under `<data>/box/logs/`. `--echo steps` adds every step's lines.
- **Supervision:** restarts a long step that exits, after a doubling
  backoff, rerunning the once steps before it; gives up past
  `box.restarts`; a step exiting 75 is a planned restart, started again
  at once with `--no-first-link`, uncounted. Stops in reverse order,
  each by a signal, a grace, a second signal.
- **The front.** On a terminal `temper box` runs the TUI with the box as
  its child (`--front`): the link and the lines go to the TUI over
  descriptors, and the box stops at its standard input's end.
- **Fake backends.** `--fake-backends` runs the box in a retained
  sandbox on fake peers (LLM, forges, GitHub, the OAuth issuer) with
  kernel-chosen ports, for walks and the welcome's demos.
- **A coding agent connected.** `temper box connect PROGRAM` binds a
  ctl directory and a skill for Claude Code or Codex to a live box,
  signing in as its owner ([connect.md](connect.md)).

## Invariants

- The box never passes a secret in an argument, the environment or a
  log; the first link's secret crosses only serve's standard input, the
  pipe carries none.
- A group's steps run in order; a dormant group's failure answers
  `failed` and leaves the box running; a once step's failure elsewhere
  gives up, exit 1, naming the step.
- `remove` closes a group's steps and removes its directory, setup file
  and record; the cache stays.
- Each child is in its own process group; on Linux each is spawned under
  a parent-death wrapper, so a killed box takes its steps with it.
- A closed terminal's hangup never counts as the second signal.

## Edges

- **serve** (the engine's routing) asks for groups and reads their
  answers; it writes a forge's setup file before asking.
- **Forge setup** gives the owned kind's steps (`temper-forge-setup`'s
  kinds); `temper-fake` gives the fake kind's.
- **Configuration** gives the three directories and the `box.*` limits
  ([the configuration](../../configuration/README.md)).
- **The clients:** the TUI front and the browser read the printed link;
  the deployment's page shows a group's steps and fetch progress.
- **systemd, a host's own units, the process tier and a container**
  arrange the same commands without the box, with no owned group.

## Decisions

- One binary, steps as its own commands: one build, nothing to install
  beside it.
- Kinds asked at runtime, not forges in the document: a forge is made
  from the client and needs no restart.
- The box prints the link before anything starts, its port already
  held, over a progress page: the user's choice; a start takes seconds.
- Errors keep the time of day in UTC; the box reads no time zone.
- The pipe's lines are no contract: both ends are one build, and the
  box's tests hold them.
- No confinement flag on the box or serve: the worker takes the mode on
  each assignment.

## In the code

- `temper-box-machine`: the step machine (`machine`), its host
  (`host`), the pipe, group records, logs, the terminal's lines and the
  front's descriptors.
- `temper-box-shell`: the `temper-box` binary's commands: the box
  (`box_command`), init, serve and its laying (`served`), fake backends,
  program login, ripgrep's try.
- `temper-client-shell-tui` (`run/front`): the TUI in front of the box;
  `temper-client-shell` (`box_connect`): `temper box connect`.
- `temper-launcher`: Claude Code's launcher for the box's agents.
- Tests: `temper/bin/temper-box/tests` (process stories),
  `testing/temper-box-kit`.

## Contracts

- [`connect.md`](connect.md): `temper box connect`, its handoff, bound
  directory and skill.
- The command line's reference pages, `temper help box` and
  `temper help commands`, are in `temper/crates/temper-docs/help/`.

## Open questions

- A box killed outright on macOS, which has no parent-death signal.
- A launchd agent for the box.
- `temper box &` in a shell with job control runs its TUI, which job
  control stops: telling a background start needs the terminal's
  foreground group from skein's shell.
- The terminal after `temper box` is killed outright keeps the TUI's
  modes.
- Unbuilt work and the questions awaiting the user:
  [`unbuilt.md`](../unbuilt.md).
