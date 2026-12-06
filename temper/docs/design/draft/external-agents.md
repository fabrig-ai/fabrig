# Coding agents outside temper: a skill and MCP

Draft, 2026-12-06, from a session with the user that day: "improve
temper integration with external coding agents like claude and codex
... 1) generate a plug-and-play skill file, I guess it could be a
temper client binary command 2) expose temper as an MCP", using MCP's
2026-07-28 revision, "and it'd be also nice to have our own internal
smith MCP bridge for driving claude use this 2026-07-28 release as
well". Local coding agents come first, and the engine's remote endpoint
waits for a milestone of its own; the MCP server lists three fixed
tools. The MCP revision is read from its specification, `2026-07-28`,
as the user gave it, and the earlier revisions from their published
texts. An independent review of the draft's first version shaped
sections 4, 6 and 7. The reasons are `external-agents.notes.md`.

## 1. In one page

- **For an agent the person runs,** on their own machine: Claude Code,
  Codex, or any program that reads a skill or speaks MCP. It works in a
  deployment for the person as ctl's driver does
  (`temper/docs/design/protocol/documentation.md`, 1), through the same
  tools (`temper/docs/design/client/ctl/README.md`, section 2).
- **Two ways in, one text.** A skill, written by `temper ctl skill`,
  tells a program with a shell how to drive `temper ctl` (section 3).
  An MCP server, `temper ctl DIRECTORY mcp`, gives the same tools to a
  program through MCP (section 6). Both are generated from
  `temper-docs` and ctl's table.
- **MCP in skein, once.** `skein-mcp` is MCP's messages with no
  transport and no policy: it decodes and routes both eras, 2026-07-28's
  stateless requests and the earlier revisions' `initialize` handshake,
  and encodes each revision's answers (section 4). smith's own MCP
  server moves onto it and gains 2026-07-28 (section 5); ctl's MCP
  server is its second user.
- **Three tools, each call one ctl call.** The server lists `help`,
  `read` and `act`; each `read` or `act` call is one ctl call, run as
  `--call` runs it, with nothing kept between calls but DIRECTORY
  (section 6). That is the stateless model 2026-07-28 asks for; a
  wait's digest is the handle the model carries to the next call, and
  an act's key is what makes a retry the same request.
- **Each row of ctl's table says how far it reaches:** a read, an act,
  or the shell's alone. Only reads and acts are served over MCP;
  sign-ins, every authorization flow, every credential and every local
  file stay the shell's (section 6.2).
- **Who the agent is stays DIRECTORY's sign-in,** pinned when the
  server starts. Over standard input and output, MCP takes credentials
  from the environment, not its OAuth; DIRECTORY is that environment.
  The agent's own DIRECTORY, signed in as a service with a narrow role,
  is the advised setup (section 7).
- **What does not change:** ctl's runner, its argument parser, its
  words, its exit statuses; the engine's checks; jig. MCP adds no
  authority and removes no check
  (`temper/docs/design/client/ctl/README.md`, section 3).
- **Later:** the engine's `/mcp` over HTTP, and MCP's OAuth for it, a
  milestone of its own (section 8).

## 2. Terms

- **The program** is the coding agent the person runs. Over MCP it is
  the client; `temper ctl DIRECTORY mcp`, or smith's agent, is the
  server.
- **Modern and legacy** are the specification's words. Modern is
  2026-07-28 and later: every request carries its version and the
  client's capabilities in `params._meta`; there is no handshake and no
  session. Legacy is 2025-11-25 and earlier: an `initialize` handshake
  opens a session scoped to the stdio process. A server serving both is
  *dual-era*.
- **A legacy client cannot move up.** A modern-only server answers its
  `initialize` with an error, and the client stops there. So a server
  a program starts keeps legacy for as long as that program speaks it.
- **The served revisions:** 2026-07-28, modern; 2025-11-25,
  2025-06-18, 2025-03-26 and 2024-11-05, legacy, smith's four today
  (`smith/crates/smith-protocol-program/src/mcp.rs`,
  `PROTOCOL_VERSIONS`).
- **The same user.** DIRECTORY is private to its operating-system user
  (`temper/docs/design/client/ctl/command-line.md`, 1.1). A program
  running as that user with a shell can read it whatever MCP serves:
  section 7's rules keep credentials out of the model's context, not
  out of reach of a shell the person granted.

## 3. The skill

- **`temper ctl skill --for PROGRAM | --out DIR`** writes the skill
  (the user, 2026-12-06), one of the two, never both:
  - **`--for claude` or `--for codex`** writes it into that program's
    own folder of the person's skills, from a table in the code of each
    program's folder and form. The table is checked against the
    publishers' documentation, and a step test pins it.
  - **`--out DIR`** writes it into any folder: another program's, a
    project's own skills, or a program's folder that has moved before
    temper's table follows.
  - **Neither:** the same bytes on stdout.

  Either way it makes the folder if it is missing and writes the file
  `SKILL.md` in it, replacing one there by a rename, so that a reader
  never sees half a file, and nothing else; it says the path it wrote.
  Like `help`, it names no DIRECTORY, reads none and works before any
  sign-in (`temper/docs/design/client/ctl/command-line.md`, 1.1).
- **Its form** is the one each program reads: a directory named for the
  skill holding a file `SKILL.md`, YAML front matter, then Markdown.
  Where each program looks, its scopes and its front matter's rules are
  10's first question, being looked up in the publishers' documentation.
- **Its front matter:** `name: temper`; a `description` saying when it
  applies, as programs read it to decide: working in a temper
  deployment for the person, reading what it holds, asking, answering,
  deciding and waiting there.
- **Its body is generated from `temper-docs`,** never written apart:
  the page `ctl` whole (`temper/crates/temper-docs/help/ctl.md`), after
  a head that says which release wrote it; that DIRECTORY is the
  person's, signed in by the person, and the agent never chooses one;
  that credentials are files the agent never prints; that the engine's
  address must be on loopback where ctl runs
  (`temper/docs/design/client/ctl/command-line.md`, 1.1); and where the
  rest is (`temper ctl help`, `temper help NAME`). The pages' tests
  already hold the page `ctl` to the parser
  (`temper/docs/design/protocol/documentation.md`, 6).
- **Bounded:** the skill is read into the program's context when it
  applies, so the whole file, front matter and head included, is at most
  12,288 bytes of UTF-8, which a step test holds.
- **Kept current by writing it again** after an upgrade: the head names
  the release, and the same command replaces the file.

## 4. The MCP layer: `skein-mcp`

### 4.1 What it owns, and what it doesn't

- **It owns MCP's messages:** JSON-RPC's envelopes; a request's id,
  typed as MCP has it, a string or an integer, never null; each
  method's parameters and each revision's results; the routing between
  eras (4.2); the refusals (4.5); a tool list's encoding from the
  server's data; and a pure line splitter for the stdio binding, bytes
  in and lines out, which skips a line past its bound and resumes at the
  next line end, holding at most the bound. It is step code
  (`skein/docs/foundation/programming-model.md`, 10).
- **It names none of its users** (`AGENTS.md`, section 1): no tool of
  smith's or temper's, no policy, no stream, no process.
- **Its users own the rest.** The host owns the streams, the process's
  life and its signals. The server owns its tools: their names,
  descriptions and schemas, given as text the layer encodes as it is;
  each server checks its own schemas at its start, smith as it does today
  (`smith/docs/design/protocol/programs-claude-code.md`, 1.3), temper
  its three (6.3). The layer loads no schema and fetches nothing.
- **smith's `smith/crates/smith-protocol-program/src/mcp/json.rs` is its
  start:** its bounded JSON helpers and its replies move; its
  permission prompt, its schema normalisation and its handling of
  calls stay smith's.

### 4.2 Two eras, one process

The layer serves both eras at once on one stdio process, and routes
each message by what it carries:

| Message | Answered |
|---|---|
| a request whose `params._meta` holds `io.modelcontextprotocol/protocolVersion` | modern (4.3), whatever came before, legacy `initialize` included |
| `initialize` without it, the first | legacy (4.4) from then on, at the revision it settles |
| a second `initialize` | refused `-32600` |
| `ping` without it, at any time | an empty result, as legacy has it |
| `notifications/initialized` | nothing |
| any other request without it, before `initialize` | refused `-32602`, naming the missing field and the modern versions served, so that a modern client with a malformed request and a legacy client that skipped `initialize` both read what to do |
| any other request without it, after `initialize` | legacy, at the settled revision |
| a request whose protocol field is not a string, or with no `io.modelcontextprotocol/clientCapabilities` | refused `-32602` |

A legacy request may carry a `_meta` of its own: only the protocol
field marks a modern one, never `_meta` alone.

### 4.3 Modern requests

- **The fields:** `params._meta["io.modelcontextprotocol/protocolVersion"]`
  and `params._meta["io.modelcontextprotocol/clientCapabilities"]`,
  required; `io.modelcontextprotocol/clientInfo`, optional, read for
  nothing but logs, as the specification asks. A version the layer
  does not serve is refused `-32022`, `data` holding `supported`, the
  modern versions, and `requested`. No method here needs a client
  capability, so `-32021` is never sent.
- **Methods:** `server/discover`, `tools/list`, `tools/call`; and the
  notification `notifications/cancelled` (4.6). Any other method is
  refused `-32601`.
- **Every result** carries `resultType: "complete"`, a tool's failure
  too, and `_meta["io.modelcontextprotocol/serverInfo"]`, the server's
  name and version.
- **`server/discover`** answers `supportedVersions`, the modern ones;
  `capabilities`, `{"tools": {}}`; and `instructions` where the server
  gives them.
- **`server/discover` and `tools/list`** carry `ttlMs`, the server's,
  a whole number of milliseconds, and `cacheScope: "private"`.
- **`tools/list` is one page:** no `nextCursor`; a request naming a
  cursor is refused `-32602`, since the layer issued none. A server's
  list must fit one answer, which its start checks.

### 4.4 Legacy requests

- **`initialize`** answers the version offered when the layer serves it,
  else its newest legacy one, as smith's does today; with
  `protocolVersion`, `capabilities`, `serverInfo` at the result's top,
  and `instructions` where the server gives them. Its revision is the
  process's from then on.
- **Each revision's shapes:**

  | Revision | A tool's result | Batches |
  |---|---|---|
  | 2024-11-05 | `content` and `isError` | none |
  | 2025-03-26 | `content` and `isError` | after `initialize`, a JSON array of requests and notifications is answered as one array of their answers; an empty array is refused `-32600` |
  | 2025-06-18, 2025-11-25 | `content`, `isError` and `structuredContent` where the server gives it | none |

  An array at any other revision, or before `initialize`, is refused
  `-32600`. A legacy result carries no `resultType`, `ttlMs` or
  `cacheScope`.

### 4.5 Refusals

| Case | Answer |
|---|---|
| a line that is not JSON | `-32700`, no id |
| JSON that is not a JSON-RPC request or notification: no `jsonrpc: "2.0"`, a null id, no method | `-32600`, with the id where it can be read, else none |
| a line past the bound | `-32600`, no id; the layer drops it and reads on |
| an unknown method | `-32601` |
| parameters that break the method's schema, a tool that is not listed, the modern fields missing or malformed | `-32602` |
| a known tool whose arguments are wrong | a result with `isError` and the server's words, so the model can mend the call |
| a notification unknown or malformed | nothing |

### 4.6 Cancellation

- **`notifications/cancelled`** names a request by its id. The layer
  turns it into a cancel the server receives, for the request with that
  id still in flight; a cancel naming none in flight, a second cancel,
  or one that arrives after the answer, is dropped, with no reply.
- **After a cancel the layer sends nothing for that request,** even an
  answer the server gives after it, so a cancel racing an answer never
  yields both.
- **Read whatever is in flight:** the layer and its hosts read every
  line even when the calls in flight are at their bound, so a cancel or
  the stream's end is never stuck behind a full table; a request past
  the bound is answered at once (6.8), and room for its answer is kept.

### 4.7 Bounds

The host gives each at its start, and the layer refuses past it: a
line's bytes in, an answer's bytes out, JSON's depth, a name's and an
id's bytes, the requests in flight, a batch's members. Each answer's
worst size, envelope, id and both renderings included, is within the
answer bound, which a step test proves at the bounds.

## 5. smith on the layer

- **smith's server keeps its relay** (`--mcp-relay`, its secret, its
  listener, `Up` and `Answer`), its tools and its permission prompt,
  and hands each message to `skein-mcp`.
- **It keeps a lifecycle,** which it lacks today
  (`smith/crates/smith-protocol-program/src/mcp/json.rs`, `message`):
  legacy's settled revision, so that a call before `initialize` is
  refused as 4.2 says.
- **A cancel reaches the agent.** `Up` gains a cancel naming the call,
  so that the agent drops a call the program gave up, and its slot
  frees.
- **It serves both eras.** The Claude Code smith runs today works with a
  server that speaks `initialize` alone (smith's live probe,
  `smith/tests/agent-process/tests/live/program.rs`); whether it also
  speaks 2026-07-28 is not recorded in the repository. Legacy stays
  until every program smith runs speaks modern.
- **The fake program speaks both:** `smith/tests/fake-claude` gains a
  modern mode, which sends `server/discover` first, or a call with no
  discover at all, and `_meta` on every request, beside its legacy one,
  so that each era has its stories. The live probe's fixture stays
  legacy, since it stands for the program as shipped.
- **smith's design says which versions it serves,** in
  `smith/docs/design/protocol/programs-claude-code.md`, 1.3.

## 6. `temper ctl DIRECTORY mcp`

### 6.1 Its start

```
temper ctl DIRECTORY mcp [--wait-most DURATION]
```

- **Started by the program,** from its MCP configuration, over
  standard input and output; DIRECTORY first, as in every call
  (`temper/docs/design/client/ctl/command-line.md`, 1.1). It checks
  DIRECTORY as a call does and exits 1 with the same line when it
  cannot use it, before reading a message.
- **It pins the sign-in:** DIRECTORY's `address` and `party` as they
  are at its start. Each call checks both again before it sends; a
  change, a sign-out or a sign-in from a shell, answers the call
  `isError`, `DIRECTORY was signed in again since this server started;
  the person restarts it`, and nothing is sent. A reissue keeps the
  party and ends its sign-ins (`temper/docs/design/client/ctl/README.md`,
  section 7): calls then fail signed out until the person signs
  DIRECTORY in again with the service's new link, the same party, and
  the server goes on.
- **`--wait-most`:** the longest a wait over MCP runs, 300 seconds by
  default, at most 3600, ctl's own bound
  (`temper/docs/design/client/ctl/tools-waiting.md`, 1). A wait asking
  more is cut to it. A program that ends a tool call sooner is set up
  with a shorter one; the programs' own timeouts are not recorded here.

### 6.2 How far each tool reaches

ctl's table holds no such fact today: its rows say how they are keyed
and parsed (`temper/docs/design/client/ctl/tools.md`, 1), and the
command line's class of a call takes every unkeyed tool but a few named
ones for a read (`temper/crates/temper-client-shell-cli/src/arguments.rs`,
`class`), so `forge link-client` and `forge link`, which change
things, count as reads.

- **Each row declares its reach,** a field of the table's `Tool` that
  every row names, so that a row added without it does not compile:
  - **read:** sends reads and watches alone and writes no file; a wait
    among them;
  - **act:** sends one keyed act, and nothing else of its own;
  - **shell:** the shell's alone.
- **The shell's alone,** never served over MCP and never offered in an
  MCP result:
  - `sign-in`, `sign-out` and `link`;
  - every tool with a file's argument in any form (`--call` already
    refuses one, `temper/docs/design/client/ctl/command-line.md`, 1.1);
  - every tool that writes a local file (`charter copy`, `way copy`,
    `account export`);
  - every authorization flow, whose input or output carries an
    address to open in a browser or a code it shows: `account connect`,
    `forge connect`, `forge install`, `forge link-client`, `forge link`,
    and any row like them;
  - every tool that answers a credential (`party make`, `party
    reissue`).
- **ctl's own class follows the field** for the lock: an act takes
  DIRECTORY's lock as today, so `forge link-client` and `forge link`
  become acts in the shell too, keyed as the table then says.
- **Proved by tests:** a step test that every row declares a reach and
  that each shell row is never listed; a ctl world's story that runs
  every read row's example over MCP against the fake engine and checks
  the engine received no act and no file was written; and a story that
  puts a known secret in DIRECTORY's token and in the fake engine's
  records and finds it in no byte the server writes, diagnostics
  included.

### 6.3 The three tools

Listed in this order, the same always:

| Tool | Arguments | Serves | Annotations |
|---|---|---|---|
| `help` | exactly one of `tool` (a group's or a tool's words), `page` (a page's name) or `search` (words); `from`, an offset, with `page` alone | `tool`: the rows, as `temper ctl help [GROUP [VERB]]`; `page`: the page, cut at `from` by `temper-docs`' `page` with `next: OFFSET` or `end` (`temper/docs/design/protocol/documentation.md`, 3); `search`: `temper-docs`' `search`; none of them: the page `ctl`'s head and the groups | read-only |
| `read` | `tool`, required, one of the read rows' words; `arguments`, required, an object | the read named | read-only |
| `act` | `tool`, required, one of the act rows' words; `arguments`, required, an object, holding `key` | the act named | not read-only; destructive |

- **Schemas:** each is JSON Schema 2020-12, an object with
  `"type": "object"` at its top, `additionalProperties: false` and no
  `oneOf`, `allOf` or `anyOf` beside it, the form Claude Code takes
  (`smith/docs/design/protocol/programs-claude-code.md`, 1.3); `help`'s
  "exactly one" is checked at the call. `tool`'s set of words and each
  description are derived from ctl's table, as its help is. `arguments`
  is an object of ctl's names, as `--call` takes them
  (`temper/docs/design/client/ctl/command-line.md`, 1.1), and ctl's
  parser checks it: the schema does not repeat its forms.
- **`act` requires a key:** every act over MCP names `key`, even where
  the shell's is optional, so that a retry the model makes after a lost
  answer, a cancel or a timeout is the same request, not a second one
  (`temper/docs/design/client/ctl/requests.md`, section 1). The model
  reuses a key only for the same ask. An act cancelled or timed out
  may have been done: its description says so, and to call again under
  the same key to learn its answer.
- **A call to the wrong tool,** a read given to `act`, an act to
  `read`, or a shell row to either, answers `isError` naming the tool
  to use, or `a shell's alone: temper ctl DIRECTORY ...` with no
  argument filled in.
- **`instructions`** say the three tools' shapes with one example
  each, and point at `help`: short, since a program may read them into
  every turn.

### 6.4 A call

- **One ctl call, as `--call` runs it**
  (`temper/docs/design/client/ctl/command-line.md`, 1.2, steps 2 to 6):
  an act takes DIRECTORY's lock, loads the small store under it, sends
  what it kept, then its own, and holds the lock until its writes are
  durable; a read or a wait takes no lock and holds an empty client
  store in memory, so it never ends another call's watches
  (`temper/docs/design/client/ctl/command-line.md`, 1.3). Each signs
  in, runs and ends its own stream.
- **Its own resources:** each call has its own connection, files and
  timers, and no call touches standard input or output; the server's
  one reader and one writer are the process's only standard streams.
  ctl's entry today opens a kernel and a one-shot host bound to the
  process's streams (`temper/crates/temper-client-shell-cli/src/start.rs`);
  the goal adds a way to run a one-shot call whose result comes back as
  a value.
- **What an act sent besides its own is in its answer:** the kept
  requests it sent again, each as ctl's `kept:` line, bounded, so that
  the model and the person see every request the call made, not only
  the one asked for.
- **An act that waits for the lock** waits ctl's lock wait
  (`temper/docs/design/client/ctl/bounds.md`, section 1), then answers
  `isError` with ctl's busy line.

### 6.5 Its answer

- **One run, both renderings:** the call's result rendered as ctl's
  text, the `content`, and as ctl's JSON, the `structuredContent` where
  the revision has it (4.4), from the same result; never a second run.
- **ctl's statuses** (`temper/docs/design/client/ctl/results.md`, 3):
  - 0: a result;
  - 3, a wait's condition not met: a result, not an error, holding
    `met: false`, why (the timeout, or the subject's watch ended), the
    document and its digest;
  - 1 and 2: a result with `isError`, ctl's line or the engine's
    refusal with its alternatives.
- **Next steps as calls this server takes:** each result's `acts:` and
  a read's follow-ups are printed as `act {...}`, `read {...}` or `help
  {...}`, built from the typed call, with its revision and a key
  placeholder where the act needs one; a shell row's as `a shell's
  alone: temper ctl DIRECTORY ...`. The table already anticipates it
  (`temper/docs/design/client/ctl/README.md`, section 11, "the rendering
  told how to print a call"). A step test parses each printed call
  through the same schema and dispatch, sending nothing.

### 6.6 Waits

- **A wait's handle is its digest,** of the subject it read. A wait
  not met answers its digest and the subject's arguments; the model
  that wants the next change calls the same read with `since` that
  digest. A wait with `until` is answered at the first delivery that
  meets it, so calling it again with the same condition and no `since`
  asks afresh (`temper/docs/design/client/ctl/tools-waiting.md`, 1).
- **An act that waits,** such as `forge setup`, waits within
  `--wait-most` too, and answers as ctl does when it runs out.

### 6.7 A cancel and the end

- **A cancel ends a call as a signal ends one**
  (`temper/docs/design/client/ctl/command-line.md`, 1.2): it sends
  nothing more and leaves DIRECTORY's kept requests as they are. A
  store write already in flight completes and the lock ends with it;
  then the call's slot frees. Nothing is answered for it (4.6).
- **Standard input's end, or a signal to the process,** cancels every
  call in flight the same way, then the process exits 0, or 128 plus
  the signal's number.
- **Standard output carries MCP alone;** anything else goes to standard
  error, which the program may show or drop.

### 6.8 Admission

- **Bounds, given at the start from ctl's own**
  (`temper/docs/design/client/ctl/bounds.md`, section 1), each refused
  at once with `isError` naming it, and the line read on:
  - calls in flight; among them, waits, each holding one of the engine's
    streams (`temper/docs/design/client/ctl/command-line.md`, 1.2), and
    acts, which take DIRECTORY's lock one at a time;
  - calls admitted in a second, so that a quick run of short calls is
    bounded too.
- **The worst answer** of each tool, ctl's largest rendering in both
  forms with the envelope, is within 4.7's answer bound; a step test
  proves it at the bounds, and a result past it is cut as ctl cuts a
  page, saying how to read on.

## 7. Who the agent is

- **DIRECTORY's sign-in, as for every call.** MCP's specification says
  a server over standard input and output takes credentials from the
  environment and not by its OAuth; here that is DIRECTORY, private to
  its user (`temper/docs/design/client/ctl/command-line.md`, 1.1).
- **The person signs DIRECTORY in, never the model.** No sign-in, no
  authorization flow, no credential and no file passes through MCP
  (6.2). A key a call names is no credential: it names a request, and
  the engine scopes it to the party
  (`temper/docs/design/client/ctl/requests.md`, section 1).
- **The agent's own DIRECTORY, advised:** the page `ctl` and the skill
  advise a DIRECTORY for each agent, signed in as a service made for it,
  with a role as narrow as its work (`party make`,
  `temper/docs/design/client/ctl/README.md`, section 7), so that what
  it does is its own in temper's history, and a reissue ends it. A
  DIRECTORY served over MCP is not signed in again from a shell while
  it serves; the pin catches it if it is (6.1).
- **jig judges each call** as the party's, as it judges a person's.
- **The program's own permissions** may be the person's second check:
  the tools carry MCP's annotations, and with reads and acts apart, a
  program that asks before a tool can be told to ask for acts alone.
  An act's approval covers the kept requests it sends again too (6.4).
  How Claude Code and Codex use annotations and rules when the person
  runs them is not recorded in the repository; smith's own settings for
  the Claude Code it runs are
  (`smith/docs/design/protocol/programs-claude-code.md`, 1.3).
- **A shell the person grants** reaches DIRECTORY anyway (section 2):
  the person who wants an agent kept from its credentials runs it with
  no shell, or as another user.

## 8. Later: the engine's `/mcp`

The endpoint `temper/docs/design/client/ctl/README.md`, section 11
names, as a milestone of its own, designed when it starts. That section
speaks of sessions, which 2026-07-28 has none of; the milestone writes
it again.

- **The same layer and the same tools,** over 2026-07-28's Streamable
  HTTP:
  - a POST per message; a request answered by JSON or by an event
    stream of that request alone, the server's choice per request; a
    notification accepted 202 with no body;
  - `MCP-Protocol-Version` on every request, `Mcp-Method` on every
    request and `Mcp-Name` on `tools/call`, each checked against the
    body: a missing or mismatched one 400 with `-32020`; an unserved
    version 400 with `-32022`; an unknown method 404 with `-32601`;
  - an `Origin` present and not allowed, 403;
  - a closed event stream, a cancel;
  - GET and DELETE answered 405, `Mcp-Session-Id` ignored, as the
    specification advises a modern-only endpoint.
  No session: each POST is one call, as each `tools/call` is in
  section 6. It needs jig's client in the engine's process
  (`jig/docs/design/protocol/service.md`, section 10).
- **Its authentication is the larger part.** To follow MCP's
  authorization:
  - the endpoint publishes its protected resource's metadata (RFC
    9728), named by its 401's challenge or found at its well-known
    path, and the issuer offers OAuth's or OpenID's discovery;
  - the program asks for tokens with the endpoint's address as its
    resource (RFC 8707), and the endpoint accepts only tokens issued
    for it, each mapped to a jig party by a rule of its own;
  - a program registers by a client ID metadata document, which the
    issuer fetches, recommended; or is registered beforehand, preferred
    where it can be; or by dynamic registration, deprecated;
  - the consent page shows the redirect's host.
- **temper's issuer** has discovery, PKCE with S256 and clients
  registered beforehand with one exact redirect
  (`temper/docs/design/protocol/openid-provider.md`, 2 and 3); it lacks
  the protected resource's metadata, tokens bound to the endpoint and
  mapped to parties, metadata documents and a consent page for programs.
- **A service's credential as a bearer** may come first, as a scheme
  of temper's own, which MCP allows; which programs can be set up with
  one is checked then.

## 9. Parts and how each is checked

Four goals, each landing on its own with its lasting design and
closing its entries in the status file:

| Goal | After | What | Checked by |
|---|---|---|---|
| The skill | none | section 3 | step tests: the front matter's fields, the whole file within 12,288 bytes, the body equal to the page `ctl`; the pages' parse test reaching the head's calls; `--for`'s table pinned, each program's folder and front matter as section 3 settles them; a shell test of `--out` and of `--for` under a scratch home, making the folder, writing and replacing |
| `skein-mcp` | none | section 4 | step tests per message of each era and revision, after 4.2's table, 4.4's shapes and 4.5's refusals; the specification's examples and a 2025-03-26 batch as fixtures; cancels: unknown, twice, after the answer; the bounds and an oversized line read past; the decoder in the fuzzy suite |
| smith on it | `skein-mcp` | section 5 | smith's MCP tests unchanged for legacy; the fake program's modern stories, with and without discover; a cancel freeing a slot; the live probe, after landing |
| `temper ctl DIRECTORY mcp` | `skein-mcp` | section 6 and 7: the table's reach, the three tools and their schemas, a call run as a value, both renderings, next steps as calls, waits, cancels, the pin and admission | 6.2's tests; step tests of a message to a call and a result to an answer, at each revision; a ctl world's stories with a fake MCP client: list, help, read, act with its key, an act retried after a lost answer and after a cancel getting its first answer, kept requests in the answer, a wait not met then resumed by its digest, a cancel during a store write, the stream's end, the pin refusing after a sign-in, calls past each bound, both eras; a process story written, run after landing |

smith's goal and temper's may run side by side once `skein-mcp` lands.

## 10. Open questions

- **Each program's folder and form,** for `--for`'s table (section 3):
  where Claude Code and Codex read a person's skills, how their
  configuration moves it, and what each requires of `SKILL.md`'s front
  matter. Being looked up in the publishers' documentation; settled in
  this draft from what they say, with their addresses.
- **When the engine's `/mcp` comes** (section 8). Recommendation: once
  the local server has been used by an agent outside temper.
- **Authorization flows for an agent with no shell** (6.2): with them
  the shell's alone, such an agent cannot connect an account or a
  forge. Recommendation: the person runs them, as today; a flow that
  hands the model an address to give the person is designed apart, if
  one is wanted.
