# external-agents: notes

The reasons behind `external-agents.md`, by its sections.

## Local first (1, 8)

- The user chose it on 2026-12-06, from three: local first, local and
  remote together, the skill alone.
- MCP's specification sends a stdio server's credentials through the
  environment, so the local server needs nothing new for identity:
  DIRECTORY is the environment. The remote endpoint needs MCP's OAuth
  on top of jig's client in the engine, the larger and riskier part;
  kept apart, it holds up nothing local.
- Every layer the local server builds is one the remote endpoint uses
  unchanged: `skein-mcp`'s requests and replies, the tools derived from
  the table, a call per request.

## Both eras (2, 4, 5)

- The specification gives a legacy client no way forward: a modern-only
  server answers its `initialize` with an error. smith's live probe
  stands for the Claude Code smith runs and answers `initialize` alone,
  so modern-only would end smith's runs if that program is legacy.
  Whether it speaks 2026-07-28 too is not recorded in the repository.
- The specification lets one stdio process serve both: a request with
  modern `_meta` is served statelessly, an `initialize` selects legacy
  for the process.

## A call per request (6)

- ctl's one-shot host already makes each call whole: sign in, send the
  kept requests, run, end the stream (`temper/docs/design/client/ctl/command-line.md`,
  1.2). Running each `tools/call` that way keeps the lock and the kept
  requests' rules as they are, and gives the statelessness 2026-07-28
  asks for, at no new design.
- One client signed in for the process's life was weighed: it saves a
  sign-in per call but holds DIRECTORY's lock, or a new rule for it,
  for as long as the program runs, and every other ctl call on that
  DIRECTORY would wait on it.

## Three tools (6)

- The user chose them on 2026-12-06, from three: these three; a tool
  per row of ctl's table; a few common tools typed apart beside a
  generic `read` and `act`.
- The table has about 140 rows, and their help pages are about 125 KB:
  a tool per row puts a large list in every turn of the program's
  model, and moves with every row added. The three keep their names;
  only the sets of words inside `read`'s and `act`'s schemas grow with
  the table, a name each.
- Each ctl result already prints what can follow as calls ready to
  make (`temper/docs/design/client/ctl/README.md`, section 1), so a model
  that reads results needs few names to start from: `help` to learn,
  `read` to look and wait, `act` to change.
- A program's permissions are per tool. With reads and acts apart, a
  person lets reads run unasked and is asked before each act, the human
  in the loop the specification recommends for tools.

## The skill's body is the page `ctl` (3)

- That page is already the driver's first read
  (`temper/docs/design/protocol/documentation.md`, 1), and its command
  lines are already held to the parser by test. A second text for
  programs would drift from it.
