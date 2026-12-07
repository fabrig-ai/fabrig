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

## The review (4, 6, 7)

- An independent review of the first version, on another model, on
  2026-12-06, found two blockers and nine major points. The blockers:
  ctl's class of a call took every unkeyed tool for a read, so the
  first version's `read` would have served `forge link-client` and
  `forge link`, which change things; and refusing file arguments alone
  left authorization flows, their addresses and codes, in the model's
  context. Sections 6.2 and 7 answer them.
- Its other points made the dual-era routing a table (4.2), gave each
  legacy revision its shapes (4.4: 2025-03-26 has batches, structured
  results start at 2025-06-18), made cancels reach the call even when
  admission is full (4.6, 5, 6.7), pinned the sign-in (6.1), required a
  key on every act (6.3), made an unmet wait a result (6.5), and
  bounded admission and answers (4.7, 6.8).
- It also asked that the opening's quotation and the user's dated
  decisions move to the notes. They stay: temper's drafts open with the
  session that asked for them and name who decided what, as
  `claude-api.md` does, and `DESIGN.md`, section 2 asks a draft's status
  to say who decided.

## Both eras (2, 4, 5)

- The specification gives a legacy client no way forward: a modern-only
  server answers its `initialize` with an error. smith's live probe
  stands for the Claude Code smith runs and answers `initialize` alone.
  Both programs now speak 2026-07-28 where a server answers
  `server/discover` (`external-agents.md`, section 10), but each falls
  back to `initialize` for a server that does not, and an older release
  or one set to legacy speaks legacy alone: modern-only would end those
  runs.
- The specification lets one stdio process serve both: a request with
  modern `_meta` is served statelessly, an `initialize` selects legacy
  for the process. Only the protocol field marks a modern request,
  since a legacy request may carry a `_meta` of its own.
- smith's four legacy revisions stay served, so 2025-03-26's batches
  are decoded: dropping that revision would change what smith answers
  today.

## The layer owns no policy (4.1)

- smith's schema rule, an object at the top with no combinator beside
  it, is Claude Code's need, not MCP's: MCP takes any 2020-12 schema.
  So each server checks its own, and the layer encodes what it is
  given.

## A call per request (6.4)

- ctl's one-shot host already makes each call whole: sign in, send the
  kept requests, run, end the stream (`temper/docs/design/client/ctl/command-line.md`,
  1.2). Running each `tools/call` that way keeps the lock and the kept
  requests' rules as they are, and gives the statelessness 2026-07-28
  asks for.
- One client signed in for the process's life was weighed: it saves a
  sign-in per call but holds DIRECTORY's lock, or a new rule for it,
  for as long as the program runs, and every other ctl call on that
  DIRECTORY would wait on it.

## Reach on each row (6.2)

- A list kept beside the table would miss a row added later; a field
  every row must name fails to compile when one is missing, and the
  stories prove what each read row sends.
- Authorization flows are the shell's because their addresses and codes
  sign someone in: the model would hold them in its context, and in
  whatever its program logs.
- The person decided on 2026-12-07 that a path is the shell's, but a
  file's words are not. Inline content is content the model already
  holds: ctl gives it no access to a file it was not handed. Refusing
  paths per call keeps the words-only form of `task message` available
  without giving MCP a way to upload an attachment.

## A key on every act (6.3)

- An MCP request's id names one request on one stream; ctl's key names
  the work across calls, processes and directories. A model that
  retries after a lost answer, a cancel or its program's timeout sends
  a new call: only the key makes it the same request.

## The pin (6.1)

- A read takes no lock and reads `address` and `token` apart, so a
  shell's sign-in during a call could mix two sign-ins. Pinning the
  party and the address at the start, and the advice of a DIRECTORY for
  each agent, keep the server's calls one party's.

## An unmet wait is a result (6.5)

- ctl's status 3 is an answer, the document and its digest, not a
  failure; as an error the model would read it as a call to mend.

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

## The programs' facts (3, 5, 6.1, 7, 10)

- Where each program reads skills, how it registers an MCP server, its
  limits on a tool call, which MCP it speaks and how it asks before a
  tool were looked up for this draft on 2026-12-06, in the publishers'
  documentation and released source, by a GPT-6.2 Sol run the owner
  had Ops arrange. `external-agents.md`, section 10 keeps the addresses;
  the goals check them again when they start, since both programs
  change often.
- **`--for` and `--out` both** (the user, 2026-12-06): the folders are
  the same knowledge either way, and in code a test pins them, which a
  page cannot; `--out` reaches a project's folder, another program's,
  or one a program has moved.
- **A folder of skills, never the skill's own directory:** the format
  wants `name` to be its directory's name, so temper makes `temper/`
  itself and no `--out` can name it otherwise.
- **Codex's `$HOME/.agents/skills`, not `$CODEX_HOME/skills`:** the
  first is the folder Codex documents; its source keeps the second for
  older setups.
- **`name` and `description` alone:** the two fields both programs and
  the format take. Claude Code's `allowed-tools` would grant approval
  for a tool, which is the person's to give.
- **240 seconds for a wait:** Codex's released default limit on a tool
  call is 300 seconds; a wait of ctl's 300 plus a sign-in would pass it.
  Its reference says 60, so the page `ctl` tells a person on Codex to
  set `tool_timeout_sec` above `--wait-most`.
- **temper writes no program's configuration:** registering a server
  and its approvals are the person's choices, one line each, which the
  page `ctl` gives.
