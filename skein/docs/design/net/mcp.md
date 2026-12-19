Contract: the Model Context Protocol's messages as `skein-mcp` serves them over the stdio binding, at 2026-07-28 and the four legacy revisions; every MCP client of smith's MCP server and of `temper ctl DIRECTORY mcp`, and the hosts that frame their lines, depend on it.

# MCP

`skein-mcp` is the Model Context Protocol's messages for a server, with no transport and no policy: it decodes JSON-RPC's messages from lines, routes each between MCP's two eras, 2026-07-28's stateless requests and the earlier revisions' `initialize` handshake, answers what the protocol answers itself, hands each tool call to its server and encodes the server's answer at the call's revision, turns a cancel into an event and writes nothing for that call after it, and holds its host's bounds. It is written from MCP's specification, revision 2026-07-28 (`https://modelcontextprotocol.io/specification/2026-07-28`), and the earlier revisions' published texts. Each refusal has fixed words, so a client and a test read the same answer.

## Lines

- **The stdio binding:** one JSON-RPC message, or one 2025-03-26 batch,
  per line; a line ends at LF. A CR before the LF stays in the line, and
  JSON reads it as whitespace.
- **The splitter** frames standard input for a host whose stream does
  not already frame lines: whatever chunks the bytes come in, each whole
  line is a message, its LF left out. It holds at most `line_bytes`
  bytes of an unfinished line. A line passing `line_bytes` is answered
  once, as it passes (Refusals), and its bytes up to and including its LF
  are dropped; the next line is read as any other. Bytes after the last
  LF when the stream ends are no message.
- **A blank line is no message:** a line holding nothing but JSON's
  whitespace is answered nothing, so a host that frames at CR as well as
  LF (io's line reads) meets no refusal at a CRLF line end.

## The server

What a server gives the layer, and what the layer writes of it. The layer names none of its users: the host owns the streams, the process and its signals; the server owns its tools, their meaning and their schemas' rules.

- **At its start,** `Server::new(about, tools, bounds)`: `About`, the server's name and version, written as `serverInfo`; the `instructions` it gives a program, written where a revision has them; and `ttlMs`, a whole number of milliseconds, written on 2026-07-28's cacheable results. Its tools, each a `Tool`, are listed in the order given, the same at every answer: its name, its description and its input schema as JSON text, and MCP's four hints, each written where it is given (A tool, written). A schema is the server's to check by its own rules; the layer reads it as one JSON object and spells it compactly as it is, members in order, so no line end reaches a line. `Bounds` are the host's (Bounds), each at least 1.
- **Refused at the start,** a server writes nothing: `Name` for a tool whose name is empty, passes `name_bytes` or is listed twice; `Schema` for one whose schema is not one JSON object; `TooLarge` when one of the layer's own answers, at an id of `id_bytes`, passes `answer_bytes`.
- **Its steps:** `line` reads one line, or the splitter's word that a line passed its bound, and makes what it answers: a `Write`, one line for the host to write, its LF included, at most `answer_bytes`, a batch's at most `batch` × `answer_bytes` + 2; a `Call`; or a `Cancel`. `answer` takes the server's answer to a call, `measure` says how many bytes its line would be, and `end` is the stream's end.
- **A `Call`** is a `tools/call` the server runs: an id the layer makes, never made twice in a server's life; the tool's name, one the server listed; and its arguments, one JSON object spelled compactly, `{}` where the request gave none. The request's id, era and revision stay the layer's.
- **The server answers every `Call` once,** cancelled or not: the answer frees the call's slot (Bounds), and a cancelled call's answer is dropped (Cancellation). An answer to a call already answered, or one the layer never made, is dropped.
- **An answer** is a tool's result: its text, written as one text content block; whether it failed, written as `isError`; and its structured content, JSON text, written where the call's revision has it. An answer whose line would pass `answer_bytes` is written instead as `isError` with the text `NAME: the answer passed its bound`, NAME the server's name. `measure` says how many bytes the line for an answer would be, its LF included, for a call in flight and not cancelled, so a server that cuts its own answers to fit can.
- **`end`** cancels each call in flight not yet cancelled, and nothing is written after it: every later line is ignored and every answer dropped.

### What a host does

- **Lines in, in order:** each line from its splitter or its own framing,
  to `line`, in the order read; the stream's end, or a signal that ends
  the process, to `end`.
- **Lines out, in order:** each `Write`, in the order made, and nothing
  else on that stream.
- **It reads whatever is in flight:** a host keeps reading while calls
  are at their bound, so a cancel or the stream's end is never stuck
  behind them, and a call past the bound is answered at once (Bounds). It
  pauses reading only while the lines it has not yet written number more
  than `calls`, which a client that does not read its answers reaches,
  and reads on as they are written; so an answer always has room.
- **Calls are the server's:** it runs each `Call` as it likes, passes
  each `Cancel` to the call it names, and answers each once.

## Routing between eras

A request is a JSON object with an `id`; a notification one without. The
layer routes each request by what it carries, in this order:

| Request | Answered |
|---|---|
| `params._meta` holding `io.modelcontextprotocol/protocolVersion` | modern (Modern requests), whatever came before, a legacy `initialize` included |
| `initialize` without it, before any is answered | legacy (Legacy requests) from then on, at the revision it settles |
| `initialize` without it, after one is answered | refused `-32600` |
| `ping` without it | an empty result, at any time |
| any other without it, before `initialize` | refused `-32602`, naming the field and every version served (Refusals) |
| any other without it, after `initialize` | legacy, at the settled revision |

- **Only the protocol field marks a modern request,** never `_meta`
  alone: a legacy request may carry a `_meta` of its own, and a `_meta`
  that is not an object holds no field.
- **A settled revision is the stream's** until its end; a modern request
  settles nothing and needs nothing settled.
- **Notifications:** `notifications/cancelled` is a cancel (Cancellation) in either
  era; every other one, `notifications/initialized` included, and every
  malformed one, is answered nothing.
- **An id in flight:** a request whose id is the id of a call in flight
  and not cancelled is refused `-32600`, since a cancel naming it could
  not say which.

## Modern requests: 2026-07-28

- **Its fields,** in `params._meta`:
  `io.modelcontextprotocol/protocolVersion`, a string within
  `name_bytes`, and `io.modelcontextprotocol/clientCapabilities`, an
  object, both required; either malformed refuses the request `-32602`,
  before its version is read. `io.modelcontextprotocol/clientInfo` and
  every other key are read for nothing. A version other than 2026-07-28
  is refused `-32022` (Refusals). No method here needs a client capability, so
  `-32021` is never sent.
- **Its methods:** `server/discover`, `tools/list`, `tools/call`; any
  other is refused `-32601`, `ping` and `initialize` among them.
- **Every result** opens with `"resultType":"complete"`, a tool's failure
  too, and closes with `_meta`,
  `{"io.modelcontextprotocol/serverInfo":{"name":NAME,"version":VERSION}}`.
  The cacheable ones, `server/discover` and `tools/list`, carry
  `"ttlMs":TTL,"cacheScope":"private"` before `_meta`.
- **Each result's members, in this order:**

  | Method | Result |
  |---|---|
  | `server/discover` | `resultType`; `supportedVersions`, `["2026-07-28"]`; `capabilities`, `{"tools":{}}`; `instructions`, where given; `ttlMs`; `cacheScope`; `_meta` |
  | `tools/list` | `resultType`; `tools`, every tool (A tool, written); `ttlMs`; `cacheScope`; `_meta` |
  | `tools/call` | `resultType`; `content`, `[{"type":"text","text":TEXT}]`; `isError`; `structuredContent`, where the answer gives it, any JSON value; `_meta` |

- **`tools/list` is one page:** no `nextCursor`. A request naming a
  `cursor` is refused `-32602`, since the layer issued none, in either
  era; the server's list fits one answer, which its start checks (The server).

## Legacy requests

### The handshake

- **`initialize`** names its `protocolVersion`, a string; one without is
  refused `-32602` and settles nothing. The layer answers the version
  offered where it is one of the four legacy revisions, else 2025-11-25,
  its newest. That revision is the stream's from then on.
- **Its result:** `{"protocolVersion":VERSION,"capabilities":{"tools":{"listChanged":false}},"serverInfo":{"name":NAME,"version":VERSION},"instructions":TEXT}`,
  `instructions` where given. Every legacy revision has these members.
  `listChanged: false` says what modern's `{"tools":{}}` says: the list
  never changes while the stream lives.
- **`ping`** answers `{}`, before `initialize` too.

### Each revision's shapes

| Revision | A tool in `tools/list` | `tools/call`'s result | Batches |
|---|---|---|---|
| 2024-11-05 | `name`, `description`, `inputSchema` | `content`, `isError` | none |
| 2025-03-26 | and `annotations` | `content`, `isError` | after `initialize` (Batches) |
| 2025-06-18, 2025-11-25 | and `annotations` | `content`, `isError`, and `structuredContent` where the answer gives an object | none |

- **A legacy result** carries no `resultType`, `ttlMs`, `cacheScope` or
  `_meta`: `tools/list` is `{"tools":[...]}`, and `tools/call`'s members
  are in the order of the modern results' table.
- **Structured content at 2025-06-18 and 2025-11-25** is an object, as
  those revisions' schemas type it: an answer whose structured content
  is another value is written there without it, its text standing alone.
  2026-07-28 takes any value; 2025-03-26 and 2024-11-05 none.

### A tool, written

- **Its members, in order:** `name`, `description`, `inputSchema`, then
  `annotations` from 2025-03-26 on, modern included.
- **`annotations`** holds the hints the tool gives, in this order:
  `readOnlyHint`, `destructiveHint`, `idempotentHint`, `openWorldHint`;
  a tool that gives none has no `annotations`. What each hint means, and
  MCP's defaults where one is left out, are MCP's.

## Batches: 2025-03-26

- **After `initialize` settles 2025-03-26,** a line holding a JSON array
  is a batch: each member is read as a line holding it alone would be,
  by the routing table, except that a member that is itself an array is
  refused `-32600` with no id. An `initialize` member is a second
  `initialize`, refused `-32600`.
- **Its answer is one line,** a JSON array of its members' answers in
  the members' order, a notification's none, written once every request
  member is answered or cancelled. A cancelled member has no answer in
  it (Cancellation); a batch left with no answer writes nothing.
- **Its calls are calls:** each `tools/call` member is a `Call` in `out`
  as its member is read, and takes its slot in flight; a member past the
  bound is answered at once (Bounds), in the array.
- **Refused whole, `-32600` with no id:** an array at any other revision
  or before `initialize`; an empty array; an array of more than `batch`
  members.
- **Its bound:** each member's answer within `answer_bytes`, its LF
  counted, so the array's line is at most `batch` × `answer_bytes` + 2.

## Refusals

Each refusal is one line,
`{"jsonrpc":"2.0","id":ID,"error":{"code":CODE,"message":MESSAGE}}`,
with `"data":DATA` after the message where the table gives one. Where no
id can be read the `id` member is left out, as MCP's error response has
it (`id?`) from 2025-11-25 on; a reader of the older revisions reads it
as JSON-RPC's null.

| Case | Code | Message | id |
|---|---|---|---|
| a line past `line_bytes` (the splitter's `Oversized`, or a `Message` longer) | `-32600` | `Invalid Request: the line passed its bound` | none |
| a line that is not one JSON value | `-32700` | `Parse error` | none |
| JSON nested past `depth` | `-32600` | `Invalid Request: nested past its bound` | none |
| an array where no batch is taken (Batches) | `-32600` | `Invalid Request: a batch, which only 2025-03-26 takes, after initialize` | none |
| an empty batch | `-32600` | `Invalid Request: an empty batch` | none |
| a batch of more than `batch` members | `-32600` | `Invalid Request: the batch passed its bound` | none |
| a value that is not an object, alone or as a batch's member | `-32600` | `Invalid Request` | none |
| an `id` that is null, neither a string nor an integer, or past `id_bytes` | `-32600` | `Invalid Request: an id is a string or an integer, within its bound` | none |
| no `jsonrpc` of `"2.0"` | `-32600` | `Invalid Request: no jsonrpc "2.0"` | its id, or none |
| no `method` that is a string | `-32600` | `Invalid Request: no method` | its id, or none |
| an id in flight (Routing between eras) | `-32600` | `Invalid Request: a request with this id is in flight` | its id |
| `params` that is not an object | `-32602` | `Invalid params: params is not an object` | its id |
| a protocol field that is not a string within `name_bytes` | `-32602` | `Invalid params: io.modelcontextprotocol/protocolVersion is not a version` | its id |
| no `io.modelcontextprotocol/clientCapabilities` object | `-32602` | `Invalid params: no io.modelcontextprotocol/clientCapabilities object` | its id |
| a modern version not served | `-32022` | `Unsupported protocol version`, with `"data":{"supported":["2026-07-28"],"requested":VERSION}` | its id |
| a second `initialize` | `-32600` | `Invalid Request: initialize was answered already` | its id |
| `initialize` with no `protocolVersion` string | `-32602` | `Invalid params: initialize names no protocolVersion` | its id |
| any other request without the protocol field, before `initialize` | `-32602` | `Invalid params: no params._meta["io.modelcontextprotocol/protocolVersion"]; this server serves 2026-07-28 with it, and 2025-11-25, 2025-06-18, 2025-03-26 and 2024-11-05 after initialize` | its id |
| an unknown method, in either era | `-32601` | `Method not found` | its id |
| `tools/list` naming a `cursor` | `-32602` | `Invalid params: this server issues no cursor` | its id |
| `tools/call` naming no listed tool, by a string within `name_bytes` | `-32602` | `Invalid params: no tool of that name` | its id |
| `tools/call` whose `arguments` is not an object | `-32602` | `Invalid params: arguments is not an object` | its id |

- **Their order** is the table's, top to bottom: the first case a
  message meets is its answer, and the layer reads no further. A request
  whose id is fine and whose `jsonrpc` is not is answered with that id.
  A message with no `id` that passes the rows down to `method` is a
  notification, answered nothing whatever follows; the rows after it are
  a request's. The rows from the protocol field to the modern version
  are a modern request's (Modern requests), those from a second `initialize` to the
  missing field a legacy one's (Routing between eras; The handshake).
- **A member the layer reads, given twice in one object,** is that
  member malformed, never a choice between the two: the envelope's
  (`jsonrpc`, `id`, `method`, `params`) refuse `-32600` or `-32602` as
  the table says for each, a field of `params` `-32602`.
- **Not refusals, but results:** a known tool whose arguments are wrong
  is the server's to answer, `isError` with its own words, so that the
  model can mend the call; a `tools/call` past the calls in flight is
  answered `isError` by the layer (Bounds); an answer past its bound is
  written as the server's section says.
- **Nothing is answered** to a notification, known or not, well formed
  or not, nor to a blank line (Lines).

## Cancellation

- **`notifications/cancelled`** names a request by `params.requestId`,
  a string or an integer. Naming a call in flight and not cancelled, it
  puts `Cancel { call }` in `out` and frees the id at once, so the
  client may use it again. Naming none, naming one cancelled already,
  naming one answered, naming a request that was never a call
  (`initialize`, `tools/list`), or malformed, it is dropped, with no
  reply. Ids of different types never match: `"1"` is not `1`.
- **After a cancel the layer writes nothing for that call:** the
  server's answer, given before or after it learns of the cancel, frees
  the call's slot and is dropped. A cancel racing an answer never yields
  both: whichever the layer reads first wins.
- **A batch member cancelled** leaves the array without its answer (Batches).
  A cancel that completes a batch writes that batch's array right after
  its `Cancel`, whether the cancel came alone or as a member of a later
  batch.
- **The stream's end** cancels every call in flight (The server).

## Bounds

The host's, given at its start, each at least 1, each refused past it:

| Bound | Bounds | Past it |
|---|---|---|
| `line_bytes` | a line's bytes, its LF left out | `-32600`, no id; the splitter drops the line and reads on |
| `answer_bytes` | a line written, its LF included; a batch's, each member's answer | at the start, `TooLarge` for the layer's own answers; for a tool's answer, the bound's `isError` (The server) |
| `depth` | JSON's nesting in a line | `-32600`, no id |
| `name_bytes` | a tool's name at the start; a method's, a tool's and a protocol version's in a request | at the start, `Name`; in a request, the case the name would be: an unknown method, no tool of that name, a protocol field that is not a version |
| `id_bytes` | a request's id, as the layer writes it: an integer's digits and sign, a string quoted and escaped | `-32600`, no id |
| `calls` | `tools/call`s in flight: made and not yet answered by the server, cancelled or not | answered at once, `isError` with the text `NAME: calls in flight are at their bound; call again once one is answered` |
| `batch` | a batch's members | `-32600`, no id |

- **The layer's own answers fit, proved at its start:** `new` measures
  every answer the layer can write by itself, at an id of `id_bytes` and
  a protocol version of `name_bytes`: each era's tool list, the
  discovery and handshake results, every refusal, the in-flight answer
  and the bound's own `isError`; and refuses `TooLarge` if one passes
  `answer_bytes`. A tool's answer is its server's to fit, `measure`
  telling it what a line would take (The server).
- **What the layer holds** is bounded by these alone: the calls in
  flight, each with its id; and the batches waiting for them, at most
  `calls`, each holding at most `batch` answers.
- **Each step's work** is bounded by its line's bytes and these bounds:
  a line makes at most one `Write` and one `Call` or `Cancel`, a batch at
  most one `Call` or `Cancel` per member, one `Write` per `Cancel` that
  completes an earlier batch, and its own `Write`, so at most `batch` + 1
  `Write`s; an answer at most one `Write`; `end` at most `calls`
  `Cancel`s.

## Decoding is the layer's, meaning the server's

- **The layer reads what MCP fixes:** the envelope, the protocol fields,
  `initialize`'s version, `tools/list`'s cursor, `tools/call`'s name and
  arguments, a cancel's request id. Everything else in a message, a
  client's info and capabilities, `_meta`'s other keys, unknown members,
  is read for nothing.
- **The server reads its arguments:** what a tool takes, which arguments
  it refuses, and with what words, are the server's, from the JSON
  object `Call` hands it. What a tool does is its own.
