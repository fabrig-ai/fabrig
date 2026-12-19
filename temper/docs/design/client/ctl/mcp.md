Contract: what `temper ctl DIRECTORY mcp` serves over MCP (its start, its three tools and their schemas, a call's answer, waits, cancels, admission and bounds); coding agents the person runs (Claude Code, Codex, any program that speaks MCP) and the person's own approvals depend on it.

# The MCP server: `temper ctl DIRECTORY mcp`

How a coding agent the person runs on their own machine drives temper
without a shell. It is a local server on standard input and output,
built on skein's MCP layer, `skein-mcp`, which answers both eras of
MCP: 2026-07-28's `server/discover` and the earlier revisions'
`initialize`. It serves three fixed tools, `help`, `read` and `act`, and
each `read` or `act` call is one ctl call, run as `--call` runs it
([`surface.md`](surface.md)). It adds no authority and removes no check.
Its row is the reference page `ctl-mcp`, and its setup lines are in the
page `ctl`, [`ctl.md`](../../../../crates/temper-docs/help/ctl.md).

## Its start

```
temper ctl DIRECTORY mcp [--wait-most DURATION]
```

- **`mcp` is a row of ctl's table** and the shell's alone, so `temper
  ctl help mcp` prints it. It takes no argument but `--wait-most`:
  `--json`, a key and every other word are usage errors, exit 1.
- **DIRECTORY first,** as in every call. Before it reads a message, the
  server opens DIRECTORY and reads `address`, `token` and `party` as a
  call that sends does. It requires DIRECTORY unbound, private, signed
  in, and with its address on loopback. When it cannot use DIRECTORY it
  exits 1 with that call's line. One case is added: a DIRECTORY with no
  readable `party` exits 1 with `temper ctl: DIRECTORY names no party;
  sign it in again to serve it over MCP`. The pin needs a party.
- **It holds no lock.** It takes none at its start and holds none
  between calls. Each act takes DIRECTORY's lock for itself.
- **The pin** is DIRECTORY's `address` and `party` as the server read
  them at its start. Each call reads both again, beside the token,
  before it sends anything:
  - Either changed, or `party` gone: the call answers `isError` with
    ctl's line `temper ctl: DIRECTORY was signed in again since this
    server started; the person restarts it`, status 1, and sends
    nothing.
  - Signed out (no token, or an empty one): the call answers ctl's own
    line, `temper ctl: DIRECTORY is not signed in`.
  - A reissue keeps the party and ends its sign-ins. Calls answer signed
    out until the person signs DIRECTORY in again with the service's new
    link. That is the same party at the same address, so the server goes
    on.

  Why: a read takes no lock and reads `address` and `token` apart, so a
  shell's sign-in during a call could mix two sign-ins. The pin keeps
  every call of the server one party's.
- **`--wait-most DURATION`** is the longest a wait over MCP runs: whole
  seconds, from 1 to 1,500, and 240 when absent. ctl's own most is
  3,600. The default leaves a call room under Codex's 300-second tool
  timeout for its sign-in and its link's 30-second deadline; the most
  stays under Claude Code's 30 minutes. A person who raises
  `--wait-most` for Codex raises its `tool_timeout_sec` above it.
- **temper writes neither program's configuration:** the person runs
  the setup line the page `ctl` gives.

## What it serves

- **Only rows whose reach is read or act.** A shell row is never listed
  in a tool's schema, never served, and never offered in a result; it
  is offered only as the shell's line (below). The shell keeps sign-in
  and sign-out, links, every path, every authorization flow and every
  credential. A content argument's words come inline as `--call` takes
  them, without opening a file. No sign-in, address to open in a
  browser, code to show or credential passes through MCP.
- **`help` and `mcp` are no `read`'s.** The `help` tool serves the help.
  `mcp` is the shell's.
- **A name several rows share** is listed under each tool whose reach
  one of those rows has. A call is served only when the row its
  arguments select has that tool's reach. Otherwise it is the wrong
  tool.

## The three tools

The server lists them in this order, the same always:

| Tool | Arguments | Serves | Annotations |
|---|---|---|---|
| `help` | at most one of `tool` (a group's or a tool's words), `page` (a page's name) or `search` (words); `from`, an offset, with `page` alone | `tool`: the rows, as `temper ctl help GROUP [VERB]`; `page`: the page from `temper-docs`, cut at `from`, ending `next: OFFSET` or `end`; `search`: `temper-docs`' search; none of them: the page `ctl`'s head and the groups, as `temper ctl help` prints them | read-only |
| `read` | `tool`, required, one of the read rows' names; `arguments`, required, an object; `json`, a boolean | the read named | read-only |
| `act` | `tool`, required, one of the act rows' names; `arguments`, required, an object that holds `key`; `json`, a boolean | the act named | not read-only; destructive |

- **Schemas:** each is JSON Schema 2020-12. Each is an object with
  `"type": "object"` at its top, `additionalProperties: false`, and no
  `oneOf`, `allOf` or `anyOf` beside it, the form Claude Code takes.
  `help`'s "at most one" is checked at the call.
- **Derived from the table:** `tool`'s set of names and each row's words
  come from ctl's table, as ctl's help does. When the table grows, only
  those sets grow, by a name each. `arguments` is an object of ctl's
  names, as `--call` takes them. ctl's parser checks it, so the schema
  does not repeat its forms. The server checks its three schemas at its
  start.
- **`act` requires a key.** Every act over MCP names `key`, even where
  the shell's is optional. A retry after a lost answer, a cancel or the
  program's timeout is then the same request, and gets the first answer.
  The model reuses a key only for the same ask. An act with no key
  answers `isError`, `an act over MCP names arguments.key: a name for
  this request, the same on every retry of it`, and sends nothing.
- **What `act`'s description says:** a cancelled or timed-out act may
  have been done, and calling it again with the same key learns its
  answer. The act's approval also covers the kept requests it sends
  again.
- **A call to the wrong tool** answers `isError` and sends nothing:
  - a read's name given to `act`: `TOOL is a read: call read`;
  - an act's name given to `read`: `TOOL is an act: call act, with a
    key`;
  - a shell row's name to either: `TOOL is the shell's alone: temper ctl
    DIR TOOL ...`, with no argument filled in;
  - a name no row has: ctl's own refusal of an unknown tool, which says
    where help lists them.
- **Paths and stdin are refused by the server before running the
  call.** A path argument, or `"-"` in an argument, including in an
  array, answers `isError` on one line naming the argument and pointing
  to the shell: `task message's file is a path: the shell's alone,
  temper ctl DIR task message ...`, or for `"-"` `TOOL's ARGUMENT is
  standard input: the shell's alone, temper ctl DIR TOOL ...`. Nothing
  is opened or sent. Standard input is
  MCP's own stream. A content argument takes the words themselves:
  `spec`, `instructions` and `body` are strings; `items` is a string for
  `settings propose` and `settings upgrade`, and an array of strings for
  `settings apply`.
- **Other arguments ctl refuses** answer `isError` with ctl's line, as
  `--call` does. Nothing is sent.
- **`instructions`** give the three tools' shapes with one example each
  and point at `help`.
- **`serverInfo`** is `temper` and its release. `server/discover` and
  `tools/list` carry `ttlMs` of 3,600,000, one hour, since the list
  never changes while the process runs.

## A call

- **One ctl call, as `--call` runs it:**
  - an act takes DIRECTORY's lock, loads the small store under it,
    sends what it kept, then its own, and holds the lock until its
    writes are durable;
  - a read or a wait takes no lock and holds an empty client store in
    memory, so it never ends another call's watches.

  Each call that reaches the engine signs in, runs and ends its own
  stream. `settings upgrade` runs offline: it opens no DIRECTORY or
  settings file, reads no overlay directory, and sends nothing.
- **Its own resources.** Each call has its own connection, its own
  files beneath the DIRECTORY the server opened at its start, its own
  timers and its own tools' root. No call reads standard input or
  writes standard output or error.
- **Its kept requests are in its answer.** An act sends again what the
  small store kept for its party. Each of those requests is in the
  answer as ctl's `kept:` line, so that the model and the person see
  every request the call made, not only the one asked for.
- **An act that waits for the lock** waits ctl's lock wait. Past it, it
  answers `isError` with ctl's busy line.
- **The pin is checked before anything is sent.** A wait is cut at
  `--wait-most` before it starts.

## Its answer

- **Text by default.** `content` is one text block: ctl's text for the
  call, its `kept:` lines and notices first, then its result. This is
  what the shell would print on standard error and standard output.
- **JSON when asked, in place of the text.** A `read` or `act` call with
  `json: true` is run as `--json` runs it. Its text block is what
  `--json` prints: the `kept:` lines' objects, then the record. At
  2025-06-18 and later, a result's record (statuses 0 and 3) is also the
  `structuredContent`. A refusal stays typed in the text block. Earlier
  revisions have no `structuredContent` and carry the text block alone.
  One run renders one form, the form asked for.

  Why text first: a program given both may hand its model the
  serialized `structuredContent` in place of the `content`, and ctl's
  text is written for agents, with next steps as calls. Its JSON is the
  contract for scripts; a model asks for JSON when it wants a record.
- **ctl's statuses:**
  - 0: a result.
  - 3, a wait's condition not met: a result, not an error. Its text says
    the condition is not met and why (the timeout, or the subject's
    watch ended), with the document and its digest. Its JSON holds
    `met: false`.
  - 1 and 2: a result with `isError`. It holds ctl's line, or the
    engine's refusal with its alternatives, typed under `json`.
  - 128 + N does not occur: a cancelled call answers nothing.
- **Next steps print as calls this server takes.** The calls a result
  prints include each `acts:` line, a read's follow-up, a `read on`, and
  a `cut:` line's call. Over MCP each prints as `read {...}`,
  `act {...}` or `help {...}`, by the row's reach, with the JSON of the
  tool's `tool` and `arguments`. A shell row prints as `the shell's
  alone: temper ctl DIR ...`.
  - A placeholder is a JSON string of its capitals, `"KEY"` or `"TEXT"`.
  - Every act printed names `"key": "KEY"`.
  - The JSON's follow-ups (`read_on`, `next`) are the same calls as
    strings.
  - Help's rows print the same way, each row's usage as its call.
    Served forms omit paths and use `CONTENTS` for inline file words.
- **The worst answer fits** the answer bound (below), so no answer is
  cut beyond what ctl's own pages cut.

## Waits

- **A wait's handle is its digest,** of the subject it read. A wait not
  met answers its digest and the subject's arguments. A model that
  wants the next change calls the same read with `since` set to that
  digest. A wait with `until` is answered at the first delivery that
  meets it, so calling it again with the same condition and no `since`
  asks afresh.
- **Cut at `--wait-most`.** A `timeout` above it is cut to it, and one
  absent is the smaller of the tool's own default and `--wait-most`.
  The same holds for an act that waits on a timeout of its own, such as
  `checkpoint`. It waits within `--wait-most` and answers as ctl does
  when it runs out. Cutting is not refusing: the call runs, shorter.

## A cancel and the end

- **A cancel ends a call as a signal ends one:**
  - It sends nothing more and leaves DIRECTORY's kept requests as they
    are. An act's request stays in the small store, and the same key
    gets its first answer.
  - A store write already in flight completes, and the lock ends with
    it. Then the call's slot frees.
  - Nothing is answered for it, even an answer that races the cancel.
- **Standard input's end, or a signal** (`SIGINT`, `SIGTERM`), cancels
  every call in flight the same way. The server waits for each call to
  be done with DIRECTORY, then exits: 0 at standard input's end, or 128
  plus the signal's number.
- **Standard output carries MCP alone.** Standard error carries only the
  start's refusal line: a call's lines are in its answer. No byte the
  server writes holds DIRECTORY's token or a request's credential.

## Admission and bounds

- **Calls at once,** each refused at once past its bound with `isError`
  naming it, while the reader reads on:

  | Bound | Figure | Refused with |
  |---|---|---|
  | calls in flight | 4 | `at most 4 calls run at once; call again when one has answered` |
  | waits among them | 2 | `at most 2 waits run at once; call again when one has answered` |
  | acts among them | 2 | `at most 2 acts run at once; call again when one has answered` |
  | calls admitted in any second | 4 | `at most 4 calls start in a second; call again` |

  Why: every call holds one of the engine's streams while it runs, and
  the person's pages and shell share them; a wait holds its stream for
  up to `--wait-most`; acts take DIRECTORY's lock one at a time; each
  call signs in, so the calls in a second bound the sign-ins it asks of
  the engine. `help` and `settings upgrade` hold no stream: they count
  among the calls in flight and in a second, but never among waits or
  acts.
- **`skein-mcp`'s bounds,** given at the start:
  - a line in: a call's bytes as `--call` takes them, 1,048,576, and
    4,096 for the envelope;
  - a value's depth: 6;
  - a tool's name and a request's encoded id: 256 bytes each;
  - the requests in flight: 8; a legacy batch: 4 members;
  - an answer out: the worst answer of each tool, with the kept lines
    and the envelope, ctl's largest JSON record once as the
    `structuredContent` and once escaped as the text block.
- **The figures are constants** of `temper-client-tools`' `limits`
  module, beside ctl's own.

## Who the agent is

- **DIRECTORY's sign-in, as for every call.** A server on standard input
  and output takes credentials from its environment and not by MCP's
  OAuth. Here that environment is DIRECTORY, private to its user.
- **The person signs DIRECTORY in, never the model.** No sign-in, no
  authorization flow, no credential and no path argument passes through
  MCP. The words of a spec, settings file or finding's body come
  inline, as the model holds them. A key a call names is no credential:
  it names a request, and the engine scopes it to the party.
- **An agent's own DIRECTORY is advised,** signed in as a service made
  for it with a role as narrow as its work (`party make`). What the
  agent does is then its own in temper's history, and a reissue ends
  it. A DIRECTORY served over MCP is not signed in again from a shell
  while it serves; if it is, the pin catches it.
- **jig judges each call** as the party's, as it judges a person's.
- **The program's own approvals** are the person's second check. With
  reads and acts apart, each program can run `help` and `read` unasked
  and ask before every `act`; the page `ctl` gives each program's
  setting.
- **A shell the person grants** reaches DIRECTORY anyway: the program
  runs as the same user. These rules keep credentials out of the model's
  context, not out of reach of a shell the person granted.
