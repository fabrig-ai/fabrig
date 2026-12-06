# Coding agents outside temper: a skill and MCP

Draft, 2026-12-06, from a session with the user that day: "improve
temper integration with external coding agents like claude and codex
... 1) generate a plug-and-play skill file, I guess it could be a
temper client binary command 2) expose temper as an MCP", using MCP's
2026-07-28 revision, "and it'd be also nice to have our own internal
smith MCP bridge for driving claude use this 2026-07-28 release as
well". Local coding agents come first; the engine's remote endpoint
waits for a milestone of its own (the user, 2026-12-06). The MCP
revision is read from its specification, `2026-07-28`, as the user
gave it. The reasons are `external-agents.notes.md`.

## 1. In one page

- **For an agent the person runs,** on their own machine: Claude Code,
  Codex, or any program that reads a skill or speaks MCP. It works in a
  deployment for the person as ctl's driver does
  (`temper/docs/design/protocol/documentation.md`, 1), through the same
  tools (`temper/docs/design/client/ctl/README.md`, section 2).
- **Two ways in, one text.** A skill, written by `temper ctl skill`,
  tells a program with a shell how to drive `temper ctl` (section 3).
  An MCP server, `temper ctl DIRECTORY mcp`, gives the same tools to a
  program through MCP (section 6). Both say the same thing, generated
  from `temper-docs`.
- **MCP in skein, once.** A transport-free MCP layer, `skein-mcp`,
  serves both eras of the protocol: 2026-07-28's requests, each
  carrying its version, and the earlier revisions' `initialize`
  handshake (section 4). smith's own MCP server moves onto it and gains
  2026-07-28 (section 5); ctl's MCP server is its second user.
- **Each MCP call is one ctl call.** `tools/call` runs as `--call`
  runs: its own sign-in, lock and kept requests, nothing kept between
  calls but DIRECTORY (section 6). That is the stateless model
  2026-07-28 asks for; a wait's digest is the handle the model carries
  to the next call. It lists three tools, `help`, `read` and `act`,
  each taking ctl's call as `--call` reads it.
- **Who the agent is stays DIRECTORY's sign-in.** Over standard input
  and output, MCP takes credentials from the environment, not its
  OAuth; ctl's DIRECTORY is that environment. A tool that reads or
  writes a file, a credential's among them, stays off MCP, as `--call`
  refuses it today (section 7).
- **What does not change:** ctl's table, runner, rendering and words;
  the engine's checks; jig. MCP adds no authority and removes no check
  (`temper/docs/design/client/ctl/README.md`, section 3).
- **Later:** the engine's `/mcp` over HTTP, and MCP's OAuth for it, a
  milestone of its own (section 8).

## 2. Terms

- **The program** is the coding agent the person runs. Over MCP it is
  the client; `temper ctl DIRECTORY mcp`, or smith's agent, is the
  server.
- **Modern and legacy** are the specification's words. Modern is
  2026-07-28 and later: every request carries its version, the client's
  capabilities and, optionally, its identity in `_meta`; there is no
  handshake and no session. Legacy is 2025-11-25 and earlier: an
  `initialize` handshake opens a session scoped to the stdio process
  or the HTTP session. A server serving both is *dual-era*.
- **A legacy client cannot move up.** A modern-only server answers its
  `initialize` with an error, and the client stops there. So a server
  a program starts keeps legacy for as long as that program speaks it.

## 3. The skill

- **`temper ctl skill [--out DIR]`** writes the skill: with `--out`,
  the file `SKILL.md` in DIR, replacing a file of that name, and nothing else; with
  none, the same bytes on stdout. Like `help`, it names no DIRECTORY,
  reads none and works before any sign-in
  (`temper/docs/design/client/ctl/command-line.md`, 1.1).
- **Its form** is the one Claude Code reads: a directory named for the
  skill holding a file `SKILL.md`, YAML front matter with `name` and
  `description`, then Markdown. Codex's form, and where each program
  looks, are checked against the publishers' documentation when the
  goal starts (section 10).
- **Its front matter:** `name: temper`; a `description` saying when it
  applies, as programs read it to decide: working in a temper
  deployment for the person, reading what it holds, asking, answering,
  deciding and waiting there.
- **Its body is generated from `temper-docs`,** never written apart:
  the page `ctl` whole (`temper/crates/temper-docs/help/ctl.md`), after
  a head that says which release wrote it, that DIRECTORY is the
  person's and the agent never chooses one, that credentials are files
  the agent never prints, and where the rest is (`temper ctl help`,
  `temper help NAME`). The pages' tests already hold the page `ctl` to
  the parser (`temper/docs/design/protocol/documentation.md`, 6).
- **Bounded:** the skill is read into the program's context when it
  applies, so its whole is within a bound the step test holds, 12 KB.
- **Kept current by writing it again** after an upgrade: the head names
  the release, and `temper ctl skill --out DIR` replaces the file.

## 4. The MCP layer: `skein-mcp`

A skein crate of step code, no transport: a message in, a typed
request out; a reply's value in, its bytes out. smith's
`smith/crates/smith-protocol-program/src/mcp/json.rs` is its start:
its bounded JSON helpers, its replies and its tool list move, and
smith's own tools and prompt stay smith's.

- **Requests it decodes:** `server/discover`, `tools/list`,
  `tools/call` with its name and arguments, `notifications/cancelled`
  with the request it ends; for legacy, `initialize`,
  `notifications/initialized` and `ping`. Any other method is refused
  `-32601`. The server's MCP knows no resources, prompts, completion,
  subscriptions, tasks, logging, sampling, roots or elicitation, and
  says so by its capabilities, `{"tools": {}}`.
- **Modern requests:** `_meta`'s `io.modelcontextprotocol/protocolVersion`
  and `clientCapabilities` required on each, refused `-32602` when
  absent; a version it does not serve refused `-32022` with `data`'s
  `supported` and `requested`. Each result carries `resultType:
  "complete"` and `_meta`'s `io.modelcontextprotocol/serverInfo`;
  `server/discover` and `tools/list` carry `ttlMs` and `cacheScope:
  "private"`. Nothing is kept from one request for the next.
- **Legacy requests:** `initialize` answers the offered version when it
  serves it, else its newest legacy one, as smith's does today, and
  selects legacy for the rest of the stdio process. The legacy versions
  are smith's four (`smith/crates/smith-protocol-program/src/mcp.rs`,
  `PROTOCOL_VERSIONS`).
- **Tools are the server's data:** each a name, a description, its
  input schema's text and its annotations (`readOnlyHint`,
  `destructiveHint`, `idempotentHint`), listed in one order always.
  Each schema has `"type": "object"` at its top and no `oneOf`, `allOf`
  or `anyOf` beside it, refused at the server's start otherwise, as
  smith's is today (`smith/docs/design/protocol/programs-claude-code.md`,
  1.3).
- **A call's answer** is text content, with `isError` where the tool
  failed, and, where the server gives one, `structuredContent`. A call
  to an unknown tool is a protocol error, `-32602`.
- **`instructions`,** the server's guide for the model, in
  `server/discover`'s result and legacy `initialize`'s.
- **stdio framing:** one message a line, no line past the server's
  bound, which is refused as JSON-RPC's `-32700` or `-32600`, without
  ending the stream. The host reads and writes the lines; the layer
  never touches a stream.
- **Bounded** as every skein layer: a message's bytes, a name's, the
  calls in flight; each bound is the host's, given at its start.
- **The HTTP binding waits for section 8.**

## 5. smith on the layer

- **smith's server keeps its relay** (`--mcp-relay`, its secret, its
  listener, `Up` and `Answer`) and its tools, and hands each message to
  `skein-mcp`. Its own `mcp/json.rs` keeps only smith's: the permission
  prompt, the outcome's and the sub-agent's schemas.
- **It serves both eras.** The Claude Code smith runs today answers to
  a server that speaks `initialize` alone (smith's live probe,
  `smith/tests/agent-process/tests/live/program.rs`); the repository
  does not record whether it also speaks 2026-07-28. Legacy stays until
  every program smith runs speaks modern.
- **The fake program speaks both:** `smith/tests/fake-claude` gains a
  modern mode, which sends `server/discover` first and `_meta` on
  every request, beside its legacy one, so that each era has its
  stories. The live probe's fixture stays legacy, since it stands for
  the program as shipped.
- **smith's design says which versions it serves,** in
  `smith/docs/design/protocol/programs-claude-code.md`, 1.3.

## 6. `temper ctl DIRECTORY mcp`

- **Started by the program,** from its MCP configuration, over
  standard input and output; DIRECTORY first, as in every call
  (`temper/docs/design/client/ctl/command-line.md`, 1.1). It checks
  DIRECTORY as a call does and exits 1 with the same line when it
  cannot use it, before reading a message.
- **Each `tools/call` is one ctl call,** run as `--call` runs it
  (`temper/docs/design/client/ctl/command-line.md`, 1.2, steps 2 to 6):
  an act takes DIRECTORY's lock and sends what the small store kept, a
  read or a wait takes none (`temper/docs/design/client/ctl/command-line.md`, 1.3), and each signs
  in, runs and ends its stream. Several run at once, each on its own
  tools' root. The process keeps nothing between calls: two programs,
  or a program and a shell, share a DIRECTORY as two shells do.
- **A wait's handle is its digest.** A wait that times out answers the
  document, its digest and that the condition is not met
  (`temper/docs/design/client/ctl/tools-waiting.md`, 1); the model
  calls again with that digest as `since`. A wait's timeout is ctl's,
  300 seconds by default and at most 3600.
- **A cancel ends a call as a signal ends one** (`temper/docs/design/client/ctl/command-line.md`,
  1.2): it sends nothing more, keeps DIRECTORY's kept requests, and
  answers nothing for that request. Standard input's end cancels every
  call in flight, then the process exits 0.
- **Three tools, fixed** (the user, 2026-12-06), listed in this order:

  | Tool | Takes | Serves | Annotations |
  |---|---|---|---|
  | `help` | `name`, optional: a group's or a tool's words, or a page's name; `from`, optional, an offset | `temper ctl help [GROUP [VERB]]` with no `name` or a tool's words, `temper help NAME` for a page (`temper/docs/design/protocol/documentation.md`, 4), a long page cut at `from` as `read_docs` cuts one (5) | read-only |
  | `read` | `tool`, required, a read's words; `arguments`, an object | any read of the table, a wait among them (`since`, `until`, `timeout`), `me`, `inbox` and `pending` | read-only |
  | `act` | `tool`, required, an act's words; `arguments`, an object | any act of the table, under its key where it is keyed | not read-only, destructive |

  `tool` and `arguments` are `--call`'s
  (`temper/docs/design/client/ctl/command-line.md`, 1.1), so a call a
  model makes is one a shell could make. `read`'s and `act`'s `tool`
  is a set of words, each the table's reads or its acts: the schema
  names every tool the model may call, and help says what each takes.
  Each description and set is derived from ctl's table
  (`temper/docs/design/client/ctl/tools.md`, 1), as its help is.
- **What none serves:** `sign-in`, `sign-out`, `link`, and every tool
  with a file's argument (section 7). A call naming one, a read given
  to `act` or an act given to `read` answers `isError` with the tool
  to use, or that the tool is a shell's alone.
- **Answers are ctl's text,** rendered as ctl prints it, with each
  result's `acts:` printed as the calls this server takes, `act
  {"tool": ..., "arguments": {...}}`, as the table already anticipates
  (`temper/docs/design/client/ctl/README.md`, section 11, "the
  rendering told how to print a call"); the `--json` value as
  `structuredContent`. Exit 0 is a result, exit 1 or 2 a result with
  `isError` and ctl's line, so the model reads why.
- **Its `instructions`** are the skill's head (section 3), short, since
  a program may read them into every turn.
- **Standard output carries MCP alone;** anything else ctl would print
  goes to standard error, as the program may show or drop it.

## 7. Who the agent is

- **DIRECTORY's sign-in, as for every call.** MCP's specification says
  a server over standard input and output takes credentials from the
  environment and not by its OAuth; here that is DIRECTORY, private to
  its user (`temper/docs/design/client/ctl/command-line.md`, 1.1).
- **The person signs DIRECTORY in, never the model.** `sign-in`,
  `sign-out` and `link`, and every tool whose argument is a file, are
  not served over MCP: `--call` already refuses a file's argument
  (`temper/docs/design/client/ctl/command-line.md`, 1.1), so a key, a link or a credential never
  passes through the model's context.
- **A party of its own, recommended:** the skill and the page `ctl`
  advise signing the agent's DIRECTORY in as a service made for it,
  with a role as narrow as its work (`party make`,
  `temper/docs/design/client/ctl/README.md`, section 7), so that what
  it does is its own in temper's history, and a reissue ends it.
- **jig judges each call** as the party's, as it judges a person's.
- **The program's own permissions** are the person's second check:
  tools carry MCP's annotations, read-only or not, so that a program
  that asks before a tool runs can be told to ask for acts alone.

## 8. Later: the engine's `/mcp`

The endpoint `temper/docs/design/client/ctl/README.md`, section 11
names, as a milestone of its own, designed when it starts:

- **The same layer and the same tools,** over 2026-07-28's Streamable
  HTTP: a POST per message, an answer as JSON or as an event stream of
  that request alone, GET and DELETE answered 405, the
  `MCP-Protocol-Version`, `Mcp-Method` and `Mcp-Name` headers checked
  against the body (`-32020`), `Origin` checked, a closed stream a
  cancel. No session: each POST is one call, as each `tools/call` is
  in section 6. It needs jig's client in the engine's process
  (`jig/docs/design/protocol/service.md`, section 10).
- **Its authentication is the larger part.** An HTTP server that
  follows MCP's authorization publishes its protected resource's
  metadata (RFC 9728), answers 401 naming it, and accepts only tokens
  issued for its own address (RFC 8707). A program registers by a
  client ID metadata document, which the issuer fetches, or is
  registered beforehand; the consent page names the redirect's host.
  temper's issuer has none of these today
  (`temper/docs/design/protocol/openid-provider.md`, 3). A bearer of a
  service's credential, which MCP's custom schemes allow, may come
  first.

## 9. Parts and how each is checked

| Part | What | Checked by |
|---|---|---|
| The skill | `temper ctl skill`, its head and body from `temper-docs` | step tests: the front matter's fields, the whole within its bound, the body equal to the page `ctl`; the pages' parse test reaching the head's calls; a shell test of `--out` writing and replacing |
| `skein-mcp` | section 4 | step tests per request of each era, refusals and bounds; the specification's examples as fixtures; the decoder in the fuzzy suite |
| smith on it | section 5 | smith's MCP tests unchanged for legacy; the fake program's modern stories; the live probe, after landing |
| `temper ctl DIRECTORY mcp` | section 6 | a step test that each row of ctl's table is in exactly one of `read`'s and `act`'s sets or among what none serves, and that each schema is section 4's object; step tests of a message to a call and a result to an answer; a ctl world's stories with a fake MCP client: list, read, act, a wait timed out then resumed by its digest, a cancel, a file's tool refused, two eras; a process story written, run after landing |

## 10. Open questions

- **Where the skill goes, and Codex's form.** Recommendation: `--out
  DIR` alone, the page `ctl` naming each program's place, checked
  against the publishers' documentation when the goal starts.
- **When the engine's `/mcp` comes** (section 8). Recommendation: once
  the local server has been used by an agent outside temper.
