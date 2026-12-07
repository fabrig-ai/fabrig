# The MCP server: `temper ctl DIRECTORY mcp`

How a coding agent the person runs on their own machine (Claude Code,
Codex, or any program that speaks MCP) drives temper without a shell. It
is a local server on standard input and output, built on skein's MCP
layer `skein-mcp` (`skein/docs/design/net/mcp.md`). It serves three fixed tools, `help`, `read` and `act`
(the user, 2026-12-06), and each `read` or `act` call is one ctl call.
It adds no authority and removes no check (`README.md`, section 3). It
was written from `../../draft/external-agents.md`, sections 6 and 7, and
its reasons are in `../../draft/external-agents.notes.md`. The engine's
own endpoint over HTTP comes later (`README.md`, section 11).

## 1. In one page

- **Started by the program**, from its MCP configuration, as
  `temper ctl DIRECTORY mcp`. It checks DIRECTORY as a call does and
  pins DIRECTORY's sign-in, its `address` and `party`, when it starts
  (section 2).
- **Three tools, the same always.** `help` reads the help pages. `read`
  serves every row of ctl's table whose reach is a read, and `act` every
  row whose reach is an act (`tools.md`, 1). A row that is the shell's
  alone is never listed, served or offered (sections 3 and 4).
- **Each call is one ctl call,** run as `--call` runs it. It has its own
  connection, files, timers and tools' root. Nothing is kept between
  calls but DIRECTORY (section 5). This is the stateless model MCP's
  2026-07-28 revision asks for. A wait's digest is the handle the model
  carries to its next call, and an act's key is what makes a retry the
  same request.
- **Every act names a key** (section 4).
- **The answer is ctl's text,** or ctl's JSON in its place when a call
  asks, as `--json` gives it. Next steps print as calls this server
  takes: `read {...}`, `act {...}` or `help {...}` (section 6).
- **Waits are cut at `--wait-most`:** 240 seconds by default, at most
  1,500 (sections 2 and 7).
- **A cancel ends a call as a signal ends one** (section 8).
- **Admission is bounded:** calls at once, waits and acts among them,
  and calls in a second (section 9).
- **Who the agent is** stays DIRECTORY's sign-in, which the person makes.
  The program's own approvals let reads run unasked and ask before each
  act (section 10).
- **What does not change:** ctl's runner, its argument parser, its
  words, its exit statuses, the engine's checks, and jig.

## 2. Its start

```
temper ctl DIRECTORY mcp [--wait-most DURATION]
```

- **`mcp` is a row of ctl's table** and the shell's alone (section 3),
  so `temper ctl help mcp` prints it. It takes no argument but
  `--wait-most`: `--json`, a key and every other word are usage errors,
  exit 1.
- **DIRECTORY first,** as in every call (`command-line.md`, 1.1). Before
  it reads a message, the server opens DIRECTORY and reads `address`,
  `token` and `party` as a call that sends does. It requires DIRECTORY
  private, signed in, and with its address on loopback. When it cannot
  use DIRECTORY it exits 1 with that call's line. One case is added: a
  DIRECTORY with no readable `party`, signed in before `party` was
  written, exits 1 with `temper ctl: DIRECTORY names no party; sign it in
  again to serve it over MCP`. The pin needs a party.
- **It holds no lock.** It takes none at its start and holds none
  between calls. Each act takes DIRECTORY's lock for itself (section 5).
- **The pin** is DIRECTORY's `address` and `party` as the server read
  them at its start. Each call reads both again, beside the token,
  before it sends anything:
  - Either changed, or `party` gone: the call answers `isError` with
    ctl's line `temper ctl: DIRECTORY was signed in again since this
    server started; the person restarts it`, status 1, and sends
    nothing.
  - Signed out (no token, or an empty one): the call answers ctl's own
    line, `temper ctl: DIRECTORY is not signed in`.
  - A reissue (`README.md`, section 7) keeps the party and ends its
    sign-ins. Calls answer signed out until the person signs DIRECTORY
    in again with the service's new link. That is the same party at the
    same address, so the server goes on.

  Why: a read takes no lock and reads `address` and `token` apart, so a
  shell's sign-in during a call could mix two sign-ins. The pin, and the
  advice of a DIRECTORY for each agent (section 10), keep every call of
  the server one party's.
- **`--wait-most DURATION`** is the longest a wait over MCP runs. It is
  a duration as ctl's arguments take one (`tools.md`, 1): whole seconds,
  from 1 to 1,500, and 240 when absent. ctl's own most is 3,600
  (`tools-waiting.md`, 1). Each program ends a tool call on limits of its
  own:
  - Codex: after its `tool_timeout_sec`. Its released source defaults it
    to 300 seconds and its reference says 60.
  - Claude Code: after 30 minutes on a stdio server with no answer and
    no progress.

  The default of 240 leaves a call room under 300 seconds for its
  sign-in and its link's deadline, 30 s (`bounds.md`, section 1). The
  most, 1,500, stays under Claude Code's 30 minutes. A person who raises
  `--wait-most` for Codex raises `tool_timeout_sec` above it (section
  10).
- **Set up by one line each,** which the page `ctl` gives with section
  10's approvals:
  - `claude mcp add --transport stdio --scope user temper -- temper ctl
    DIRECTORY mcp`, kept in Claude Code's own configuration;
  - `codex mcp add temper -- temper ctl DIRECTORY mcp`, kept as
    `[mcp_servers.temper]` in Codex's `config.toml`.

  temper writes neither program's configuration: the person runs the
  line. Both programs, at Claude Code 2.1.337 and Codex 0.174.0, first
  ask a stdio server `server/discover` and speak 2026-07-28 with one that
  answers it. An older program, or one set to legacy, sends `initialize`.
  The server answers both eras, as `skein-mcp` routes them
  (`skein/docs/design/net/mcp.md`, section 4).

## 3. What it serves

- **Only rows whose reach is read or act** (`tools.md`, 1). A shell row
  is never listed in a tool's schema, never served, and never offered in
  a result. It is offered only as the shell's line (section 6). The shell
  keeps sign-in and sign-out, links, every path, every authorization
  flow and every credential. A content argument's words come inline as
  `--call` takes them, without opening a file. No sign-in, address to
  open in a browser, code to show or credential passes through MCP.
- **`help` and `mcp` are no `read`'s.** The `help` tool serves the help.
  `mcp` is the shell's.
- **A name several rows share** is listed under each tool whose reach
  one of those rows has. A call is served only when the row its
  arguments select has that tool's reach. Otherwise it is the wrong tool
  (section 4).

## 4. The three tools

The server lists them in this order, the same always:

| Tool | Arguments | Serves | Annotations |
|---|---|---|---|
| `help` | at most one of `tool` (a group's or a tool's words), `page` (a page's name) or `search` (words); `from`, an offset, with `page` alone | `tool`: the rows, as `temper ctl help GROUP [VERB]`; `page`: the page from `temper-docs`, cut at `from` as `temper-docs`' `page` cuts it, ending `next: OFFSET` or `end` (`../../protocol/documentation.md`, 3); `search`: `temper-docs`' `search`; none of them: the page `ctl`'s head and the groups, as `temper ctl help` prints them | read-only |
| `read` | `tool`, required, one of the read rows' names; `arguments`, required, an object; `json`, a boolean | the read named | read-only |
| `act` | `tool`, required, one of the act rows' names; `arguments`, required, an object that holds `key`; `json`, a boolean | the act named | not read-only; destructive |

- **Schemas:** each is JSON Schema 2020-12. Each is an object with
  `"type": "object"` at its top, `additionalProperties: false`, and no
  `oneOf`, `allOf` or `anyOf` beside it. That is the form Claude Code
  takes (`smith/docs/design/protocol/programs-claude-code.md`, 1.3).
  `help`'s "at most one" is checked at the call.
- **Derived from the table:** `tool`'s set of names and each row's words
  come from ctl's table, as ctl's help does. When the table grows, only
  those sets grow, by a name each, and the descriptions stay short.
  `arguments` is an object of ctl's names, as `--call` takes them
  (`results.md`, 2, `--call`'s arguments). ctl's parser checks it, so the
  schema does not repeat its forms. The server checks its three schemas
  at its start.
- **`act` requires a key.** Every act over MCP names `key`, even where
  the shell's is optional (`requests.md`, section 1). A retry after a
  lost answer, a cancel or the program's timeout is then the same
  request, and gets the first answer. The model reuses a key only for
  the same ask. An act with no key answers `isError`, `an act over MCP
  names arguments.key: a name for this request, the same on every retry
  of it`, and sends nothing.
- **What `act`'s description says:** a cancelled or timed-out act may
  have been done, and calling it again with the same key learns its
  answer. The act's approval also covers the kept requests it sends
  again (section 5).
- **A call to the wrong tool** answers `isError` and sends nothing:
  - a read's name given to `act`: `TOOL is a read: call read`;
  - an act's name given to `read`: `TOOL is an act: call act, with a
    key`;
  - a shell row's name to either: `TOOL is the shell's alone: temper ctl
    DIR TOOL ...`, with no argument filled in;
  - a name no row has: ctl's own refusal of an unknown tool, which says
    where help lists them (`results.md`, 3).
- **Paths and stdin are refused by the server before running the call.** A
  path argument or `"-"` in an argument, including in an array, answers
  `isError` on one line naming the argument and pointing to the shell:
  `task message's file is a path: the shell's alone, temper ctl DIR task
  message ...`. Nothing is opened or sent. Standard input is MCP's own
  stream; even content and text arguments cannot name it. A content
  argument takes the words themselves, not a path: `spec`, `instructions`,
  and `body` are strings; `items` is a string for `settings propose` and
  `settings upgrade`, and an array of strings for `settings apply`.
- **Other arguments ctl refuses** answer `isError` with ctl's line, as
  `--call` does (`results.md`, 3). Nothing is sent.
- **`instructions`** give the three tools' shapes with one example each
  and point at `help`. They are short, since a program may read them
  into every turn.
- **`serverInfo`** is `temper` and its release. `server/discover` and
  `tools/list` carry `ttlMs` of 3,600,000, one hour, since the list
  never changes while the process runs.

## 5. A call

- **One ctl call, as `--call` runs it** (`command-line.md`, 1.2, steps 2
  to 6):
  - an act takes DIRECTORY's lock, loads the small store under it,
    sends what it kept, then its own, and holds the lock until its
    writes are durable;
  - a read or a wait takes no lock and holds an empty client store in
    memory, so it never ends another call's watches (`command-line.md`,
    1.3).

  Each call that reaches the engine signs in, runs and ends its own
  stream. Its class, and so its lock, follow its row's reach
  (`command-line.md`, 1.3). `settings upgrade` runs offline: it opens no
  DIRECTORY or settings file, reads no overlay directory, and sends nothing.
- **Its own resources.** Each call has its own connection, its own
  files beneath the DIRECTORY the server opened at its start, its own
  timers and its own tools' root. No call reads standard input or
  writes standard output or error. The server's one reader and one
  writer are the process's only standard streams. A call's result
  comes back to the server as a value: its status, and what the shell
  would print on standard error and standard output, as text or, when
  asked, as JSON. ctl's shell runs its one call through the same
  calls, and prints the value.
- **Its kept requests are in its answer.** An act sends again what the
  small store kept for its party (`command-line.md`, 1.2, step 4). Each
  of those requests is in the answer as ctl's `kept:` line, so that the
  model and the person see every request the call made, not only the
  one asked for. The lines are bounded as the store's records are.
- **An act that waits for the lock** waits ctl's lock wait
  (`bounds.md`, section 1). Past it, it answers `isError` with ctl's
  busy line.
- **The pin is checked before anything is sent** (section 2). A wait is
  cut at `--wait-most` before it starts (section 7).

## 6. Its answer

- **Text by default.** `content` is one text block: ctl's text for the
  call, its `kept:` lines and notices first, then its result. This is
  what the shell would print on standard error and standard output.
- **JSON when asked, in place of the text.** A `read` or `act` call with
  `json: true` is run as `--json` runs it (`results.md`, 2). Its text
  block is what `--json` prints: the `kept:` lines' objects, then the
  record. At 2025-06-18 and later, modern included, a result's record
  (statuses 0 and 3) is also the `structuredContent`, as MCP asks that
  structured content come as text too. A refusal stays typed in the
  text block. Earlier revisions have no
  `structuredContent` and carry the text block alone. One run renders
  one form, the form asked for.

  Why text first: Codex 0.174.0 gives its model the serialized
  `structuredContent` in place of the `content` whenever both come. ctl's
  text is written for agents and prints next steps as calls. Its JSON is
  the contract for scripts. A model asks for JSON when it wants a
  record. Rendering both from one run would thread a third form through
  every tool's rendering, and no program reads both. This departs from
  the draft (`../../draft/external-agents.status.md`).
- **ctl's statuses** (`results.md`, 3):
  - 0: a result.
  - 3, a wait's condition not met: a result, not an error. Its text says
    the condition is not met and why (the timeout, or the subject's
    watch ended), with the document and its digest. Its JSON holds
    `met: false`.
  - 1 and 2: a result with `isError`. It holds ctl's line, or the
    engine's refusal with its alternatives, typed under `json`.
  - 128 + N does not occur: a cancelled call answers nothing (section 8).
- **Next steps print as calls this server takes.** The calls a result
  prints include each `acts:` line, a read's follow-up, a `read on`, and
  a `cut:` line's call. Over MCP each prints as `read {...}`,
  `act {...}` or `help {...}`, by the row's reach, with the JSON of the
  tool's `tool` and `arguments`. A shell row prints as `the shell's
  alone: temper ctl DIR ...`, as the shell would print it.
  - Each is built from the typed call, the way the shell's lines are,
    with its revisions and numbers.
  - A placeholder is a JSON string of its capitals, `"KEY"` or `"TEXT"`.
  - Every act printed names `"key": "KEY"`.
  - The JSON's follow-ups (`read_on`, `next`) are the same calls as
    strings.
  - Help's rows print the same way, each row's usage as its call.
    Served forms omit paths and use `CONTENTS` for inline file words.
  - The tools' root prints them by the parts its host gives it
    (`README.md`, section 11, "the rendering told how to print a call"):
    the shell's or the server's.
- **The worst answer fits** the answer bound (section 9), so no answer
  is cut beyond what ctl's own pages cut (`results.md`, 4).

## 7. Waits

- **A wait's handle is its digest,** of the subject it read. A wait not
  met answers its digest and the subject's arguments. A model that
  wants the next change calls the same read with `since` set to that
  digest. A wait with `until` is answered at the first delivery that
  meets it. So calling it again with the same condition and no `since`
  asks afresh (`tools-waiting.md`, 1).
- **Cut at `--wait-most`.** A `timeout` above it is cut to it, and one
  absent is the smaller of the tool's own default and `--wait-most`.
  The same holds for an act that waits on a timeout of its own, such as
  `checkpoint` and its 10 minutes. It waits within `--wait-most` and
  answers as ctl does when it runs out. Cutting is not refusing: the
  call runs, shorter.

## 8. A cancel and the end

- **A cancel ends a call as a signal ends one** (`command-line.md`, 1.2):
  - It sends nothing more and leaves DIRECTORY's kept requests as they
    are. An act's request stays in the small store, and the same key
    gets its first answer.
  - A store write already in flight completes, and the lock ends with
    it. Then the call's slot frees.
  - Nothing is answered for it: `skein-mcp` sends nothing after a
    cancel, even an answer that races it
    (`skein/docs/design/net/mcp.md`, section 9).
- **Standard input's end, or a signal** (`SIGINT`, `SIGTERM`), cancels
  every call in flight the same way. The server waits for each call to
  be done with DIRECTORY, then exits: 0 at standard input's end, or 128
  plus the signal's number.
- **Standard output carries MCP alone.** Standard error carries only the
  start's refusal line: a call's lines are in its answer. No byte the
  server writes holds DIRECTORY's token or a request's credential.

## 9. Admission and bounds

- **Calls at once,** each refused at once past its bound with `isError`
  naming it, while the reader reads on:

  | Bound | Figure | Refused with |
  |---|---|---|
  | calls in flight | 4 | `at most 4 calls run at once; call again when one has answered` |
  | waits among them | 2 | `at most 2 waits run at once; call again when one has answered` |
  | acts among them | 2 | `at most 2 acts run at once; call again when one has answered` |
  | calls admitted in any second | 4 | `at most 4 calls start in a second; call again` |

  Why these figures: every call holds one of the engine's streams while
  it runs (`command-line.md`, 1.2). The deployment admits 8 at
  `temper-box init` and 2 at the small profile
  (`../../protocol/configuration/limits-client.md`, 1), and the person's
  pages and shell share them. A wait holds its stream for up to
  `--wait-most`. Acts take DIRECTORY's lock one at a time, so a second
  waits out the first within the lock's wait. Each call signs in, so the
  calls in a second bound the sign-ins it asks of the engine. `help`
  and `settings upgrade` hold no stream. They count among the calls in
  flight and in a second, but never among waits or acts.
- **`skein-mcp`'s bounds** (`skein/docs/design/net/mcp.md`, section
  10), given at the start:
  - a line in: a call's bytes as `--call` takes them (`bounds.md`,
    section 1, `tools.ask_bytes`, 1,048,576) and 4,096 for the envelope,
    1,052,672 bytes before its line feed;
  - a value's depth: 6, ctl's decoded call's 3, the request's and its
    params' 2, and 1 for a legacy batch;
  - a tool's name and a request's encoded id: 256 bytes each;
  - the requests in flight: 8, the calls in flight and room to answer a
    refusal at once; a legacy batch: 4 members;
  - an answer out: the worst answer of each tool, with the kept lines and
    the envelope. That is the larger of two: ctl's largest text, each
    byte escaped as JSON may escape it; and ctl's largest JSON record
    (`bounds.md`, section 1), once as the `structuredContent` and once
    escaped as the text block: 648,131,168 bytes with its line feed
    (`limits::MCP_ANSWER_BYTES`).

  `settings upgrade` can print a whole settings file up to the JSON
  result bound plus its line feed, with no kept lines. Even duplicated
  as structured content and escaped text, it fits inside this bound.
  A step test checks both cases.
- **The figures are constants** of `temper-client-tools`' `limits`
  module, beside ctl's own (`bounds.md`, section 1).

## 10. Who the agent is

- **DIRECTORY's sign-in, as for every call.** MCP's specification says
  a server on standard input and output takes credentials from its
  environment and not by MCP's OAuth. Here that environment is
  DIRECTORY, private to its user (`command-line.md`, 1.1).
- **The person signs DIRECTORY in, never the model.** No sign-in, no
  authorization flow, no credential and no path argument passes through
  MCP (section 3). The words of a spec, settings file or finding's body
  come inline, as the model holds them. A key a call names is no
  credential: it names a request,
  and the engine scopes it to the party (`requests.md`, section 1).
- **An agent's own DIRECTORY is advised.** The page `ctl` advises a
  DIRECTORY for each agent, signed in as a service made for it with a
  role as narrow as its work (`party make`, `README.md`, section 7). What
  the agent does is then its own in temper's history, and a reissue ends
  it. A DIRECTORY served over MCP is not signed in again from a shell
  while it serves. If it is, the pin catches it (section 2).
- **jig judges each call** as the party's, as it judges a person's.
- **The program's own approvals** are the person's second check. With
  reads and acts apart, each program can run `help` and `read` unasked
  and ask before every `act`. The page `ctl` gives each setting:
  - Claude Code: in its `settings.json`, `permissions.allow` holds
    `mcp__temper__help` and `mcp__temper__read`, and `permissions.ask`
    holds `mcp__temper__act`.
  - Codex: under `[mcp_servers.temper]`, `default_tools_approval_mode =
    "writes"` asks before every tool not marked read-only, here `act`
    alone. `tool_timeout_sec = 300` keeps a wait of 240 seconds, the
    default, within the call's limit, since Codex's reference gives 60.

  smith's own settings for the Claude Code it runs are smith's
  (`smith/docs/design/protocol/programs-claude-code.md`, 1.3).
- **A shell the person grants** reaches DIRECTORY anyway: the program
  runs as the same user. A person who wants an agent kept from its
  credentials runs it with no shell, or as another user. These rules
  keep credentials out of the model's context, not out of reach of a
  shell the person granted.

## 11. Testing

- **Step tests:**
  - The tools' list, with no shell row in either tool's names, and each
    schema in section 4's form.
  - A message to a call, at each served revision and in both eras.
  - A result to an answer, at each revision: text, JSON, `isError` for
    statuses 1 and 2, and status 3 as a result with `met: false`.
  - Each printed next step, in text and JSON, parsed through the same
    schema and dispatch, sending nothing. Placeholders are replaced as
    the pages' parse test replaces them (`testing.md`, 5).
  - Each tool's worst answer within the answer bound.
- **Stories with a fake MCP client** run against the fake engine in
  `temper-client-shell-cli`'s tests, beside `--call`'s own:
  - the list;
  - `help`, each kind;
  - a read;
  - an act with its key, and an act with none, refused;
  - a words-only `task message` sends once under its key; an attachment
    path is refused without calling the engine;
  - `task amend` with an inline spec gets the same answer when retried
    under its key, with one decision;
  - `settings propose` and `finding file` carry inline items and body;
  - `settings upgrade` answers with no engine request or file written;
  - an act retried after a lost answer, and one after a cancel, each
    getting its first answer and sent once;
  - kept requests in an act's answer;
  - a wait not met, then resumed by its digest;
  - a cancel during a store write: the write completes, the lock ends,
    and nothing is answered;
  - standard input's end while calls run;
  - the pin refusing after a sign-in from the shell;
  - calls past each of section 9's bounds;
  - both eras;
  - every read row's example over MCP, the engine receiving no act and
    no file written.
- **One known secret,** put in DIRECTORY's token and in the fake
  engine's records, is found in no byte the server writes, standard
  error included.
- **The process tier** (`testing.md`, 4): one story starts the built
  `temper ctl DIRECTORY mcp` against a box. It asks `server/discover`,
  lists the tools, reads `me`, makes an act with its key, and ends at
  standard input's end, exit 0. It is written and compiled, and run
  after landing.

## 12. Later

- **The engine's `/mcp`** over HTTP, for programs that cannot start a
  local process: the same tools, each POST one call, as each `tools/call`
  is here (`README.md`, section 11).
- **Progress notifications** for a long wait, should a program's idle
  limit come under `--wait-most`. Neither program's does today.

## 13. Open questions

- **Authorization flows for an agent with no shell** (section 3): with
  them the shell's alone, such an agent cannot connect an account or a
  forge. Default: the person runs them, as today. A flow that hands the
  model an address to give the person would be designed apart, if one is
  wanted.
