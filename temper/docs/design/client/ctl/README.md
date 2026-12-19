# ctl: temper for agents

## Purpose

`temper ctl` is how an agent works in a deployment for a person: it
reads what temper holds, acts through jig's operations and waits for
what changes, one call per process, or over MCP for a coding agent with
no shell. QA's passes after landing are such an agent. It serves no
person's page, starts no deployment and adds no authority: the engine
judges each call as the party's, as it judges a person's.

## Ideas

- **The plumbing, not the pages.** Tools read jig's typed documents,
  with stable numbers, revisions and offered acts, and temper's forge
  family; never a page, a screen position or a layout. No page is a
  tool's prerequisite.
- **One table.** Each tool is one row: its name (`GROUP VERB`, a noun of
  temper's), arguments with types and bounds, result record, keyedness,
  reach and notes. The parser, `--call`'s JSON, help, the generated
  reference pages and MCP's schemas all derive from it.
- **Reach,** on every row: *read* (reads and watches, no file written),
  *act* (one keyed act), *shell* (sign-ins, links, paths, credentials,
  authorization flows, local files; with or without DIRECTORY's lock),
  or *retired* (refuses, naming what replaced it). Reach decides the
  lock and what MCP serves.
- **A call is a value:** a row and its arguments, from argv or JSON,
  checked against the table before anything is sent. The runner takes
  a call and gives back its result; the host interprets neither.
- **DIRECTORY** is one party's private sign-in, kept requests and engine
  address, named first in every call. A *bound* directory, from `temper
  box connect`, finds its own Box and signs in an owner; an *unbound*
  one signs in by a printed or asked link, or as a service.
- **Results say what can follow:** a read prints its document, its
  offered acts as calls ready to copy, and for a watched subject its
  digest. Text is temper's words; `--json` is the scripts' record.
- **A wait is a read** of a watched subject given `--since DIGEST` or
  `--until CONDITION`: level-triggered, bounded by `--timeout`.
- **Each request once.** An act carries a key the agent names, or one
  the table draws; the engine answers the same key with its first
  answer. A request carrying a secret is sent once and never kept.
- **Kept requests:** what an act sent stays in DIRECTORY's small store
  until its answer is durable; the next call that sends sends it again.
- **Areas** group the rows: chats to landed changes, goals and plans,
  parties and projects, LLM accounts, forges, milestones, findings,
  ways, workers, settings and charter overlays.
- **The skill and MCP:** `temper ctl skill` writes the page `ctl` as an
  Agent Skill; `temper ctl DIRECTORY mcp` serves `help`, `read` and
  `act`, each call one ctl call.

## Invariants

- No tool sends before the table accepts its call; a usage error sends
  nothing.
- Exit 2 is the engine's refusal; ctl's own failures are 1, but for a
  retired tool and `task stop` without its reason, refused 2 unsent.
- A named key is derived from the name alone, never DIRECTORY or the
  clock, so a rerun from any directory of the party is the same request.
- A call that sends takes DIRECTORY's lock; reads and waits never do,
  start with no kept requests, and end no other call's watches.
- Every result has a ceiling in rows and bytes; a cut says so and
  prints the call that reads on. Paths and authorities are never cut.
- Secrets come from private files, never argv, never printed, never
  over MCP; ctl opens no browser and runs no program.
- `temper-client-tools-jig` names nothing of temper's; a boundary test
  holds it.
- A client narrows a receiving bound below what the engine admits only
  for a window it asks for itself; a record past a bound is its watch's
  alone, never the stream's. A check in `temper/tests/client` holds it.

## Edges

- **jig:** `jig-client` in one-shot mode over `jig-client-shell-native`;
  its requests table, watches, documents, words and helpers. ctl adds
  no jig operation: a missing one is jig's to build.
- **Forge:** temper's forge family through `temper-client-domain-forge`;
  diffs, CI and reviews an agent reads with its own tools, by the ids
  and links ctl prints. See [forge](../forge/README.md).
- **Box and setup:** a bound directory follows
  [setup](../../protocol/setup/README.md)'s Box connect; ctl reaches an
  engine on loopback only.
- **Help pages:** `temper-docs` holds the page `ctl` and the generated
  `ctl-GROUP` reference pages, checked against the table.
- **Command lines:** `ctl` is a row of `temper`'s and `temper-box`'s
  tables, internal; see [cli](../../cli/README.md).
- **Readers:** QA's tool briefs its agents with ctl's pages; coding
  agents use the skill or MCP; the TUI and web are the person's, apart.

## Decisions

- Agents drive jig's documents, not the text view: its numbers move
  between prints and its chrome costs context on every read.
- One call per process, not a session daemon: nothing to leak or
  restart; DIRECTORY is the only state between calls.
- Text by default, JSON on request; over MCP one form per answer, since
  a program given both may hand its model only the structured one.
- Waits are reads with flags, not a `wait` tool, so a read's digest is
  a wait's first delivery.
- MCP serves three fixed tools, not one per row: the list never changes
  while it runs, and approvals split cleanly into reads and acts.
- Every act over MCP requires a key, so a cancelled or timed-out call
  retried is the same request.
- MCP serves no shell row: credentials and authorization flows stay
  with the person.
- Amounts print in hundreds of spend units with two decimals; JSON
  keeps jig's integers.
- Landed drafts have no tools: a script names its draft in a start's
  words or a chat's documents.

## In the code

- `temper-client-tools`: the table (`table`), the tools' root (`root`),
  bounds (`limits`), help, MCP's routing and admission (`mcp`), and the
  settings, way, finding, milestone and goal tools.
- `temper-client-tools-jig`: jig's part, re-exported as `jig`: the rows,
  argv and JSON calls, the runner, digests and conditions, rendering.
- `temper-client-tools-attention`, `-forge`, `-history`: attention and
  status, forges and repositories, landing history; each depends on
  `-jig` alone among the tools.
- `temper-client-shell-cli`: the host: argv to a call, DIRECTORY and its
  lock, bound directories, the one-shot host, printing and exits, the
  MCP server over `skein-mcp`.
- `temper-docs`: the page `ctl`, the `ctl-GROUP` reference pages, the
  skill.
- Tests: step tests in each crate; joined stories in `temper/tests/client`.

## Contracts

- [`surface.md`](surface.md): what ctl publishes to scripts and agents
  beyond its reference pages: calls, results, exits, keys, waits, bounds.
- [`mcp.md`](mcp.md): the MCP server's tools, calls and answers.
- The page `ctl` and the `ctl-GROUP` reference pages under
  `temper/crates/temper-docs/help/`.

## Open questions

- What was asked and isn't built, and the questions left for the user:
  [`unbuilt.md`](unbuilt.md).
