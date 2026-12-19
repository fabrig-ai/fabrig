# HTTP

## Purpose

`skein-http`: the protocol machines for HTTP/1.1, client and server, and
for server-sent events, reader and writer, which every service that
talks HTTP stacks. They are step machines of a connection's stack, over
TLS's plaintext, a socket or a pipe, and under the service's own
decoders, and depend on lib alone.

## Ideas

- **Four machines, one shape.** The client, the server, the event
  reader and the event writer each have their own vocabulary, `Limits`
  and `waiting()`, and the model's `up` and `down` entry points; the
  service's protocol layer translates between theirs and the domain's.
- **One exchange at a time.** A client connection carries one exchange
  and is used again when both sides allow it; a server reads the next
  request only when the side above asks for it (`Next`), so a service's
  entrance is where it chooses to ask.
- **Two streams per exchange,** each a `lib::stream` face: the request
  body and the response body, beside the exchange's events. The client
  is the side below of both, and so is the server of its two. A machine
  stacked on a body (the event reader or writer, a JSON tokenizer) cannot
  tell it from a socket.
- **Heads a line at a time:** each line a scan within what is left of
  the head's budget, parsed into a bounded head as it comes. The start
  line's `Method` and `Version`, a field (`Header`) and the reading of
  framing and persistence (`header`) are shared by both sides; each
  keeps its own policy for what it accepts.
- **One body reader** (`body`) for a response's body and a request's,
  by length, by chunks or to the end of the stream, reading below only
  what a demand above still needs, in the demand's own shape, with the
  carry-over in an intake of `Limits::read`.
- **Room first.** Before it reads anything of a request, the server
  sets aside room for the longest response head it writes and holds it,
  so whatever the request comes to goes down at once.
- **Refuse at the entrance.** What is wrong with a request's head the
  server answers itself, small and fixed, and the connection ends; bad
  framing in a body closes unanswered ([`wire.md`](wire.md)).
- **An event's data goes up as a stream.** The reader reads a line at a
  time by lib's line scan, ending at LF, CRLF or CR alone; an event's
  data lines go up as they are read, joined by LF, and its type and the
  last event ID go up at its blank line (`Dispatched`). The reader holds
  a piece of a line, never an event.
- **The writer frames each event sized,** a block of its own ended by a
  blank line, and sends it in pieces within the room it is granted.
- **A head prints its lengths,** never its target or values: a
  `Header`, a server's `Call` and the request line being read, and a
  client's written head. A client's `Call` is the side above's own and
  prints its target.

## Invariants

- A call gets exactly one terminal event, `Done(Reuse)` or `Failed`; a
  `Next`, an event or a comment exactly one answer; `Close` answers
  `Closed` in any state, withdraws what was demanded below, and leaves
  the stream below to its owner.
- What the side above gets wrong is a refusal, checked in a fixed order,
  that writes nothing and leaves the machine as it was; a call or request
  out of turn is the side above's bug, asserted and never tested.
- Every byte held is under a limit: heads, field lists, intakes, the
  writer's frame. Calls, pieces and boxes emitted pass to their owner.
- Each machine's largest demand is checked at startup by whoever stacks
  it against the side below (`largest_read`, `largest_room`,
  `largest_demand`); the client's and server's limits pass `valid`.
- Framing headers that conflict are refused on both sides, never
  resolved.
- An event cut short is never dispatched: its data stream fails, and the
  side above drops what it read.
- Every event the writer writes is one a reader dispatches, and reads
  back as written, its line endings as LFs.

## Edges

- **lib:** streams, the intake and its scans, `Env`, `Queue`, the wall
  clock the server dates its heads by.
- **Below:** TLS's plaintext, an io socket, a pipe, or in WebAssembly a
  platform's fetch body; the stack's owner closes the stream.
- **Above:** skein-json's tokenizer and collector on a body or an
  event's data; the LLM, forge and OAuth connections; fake peers;
  smith's, jig's and temper's services and shells.
- **The connection** arms deadlines from each machine's `waiting()`, and
  asks the server whether its last request was read whole before io's
  close without the wait.

## Decisions

- Two stream faces, not one for both directions: a reader on the body
  would share demands with the upload's writer, and a response mid-upload
  could leave the writer's demand for room unanswered.
- The client holds the body's carry-over and reads in the demand's
  shape: reading ahead would hold a slow event stream for a fill.
- The request body goes by length only: chunked uploads wait for a user.
- A response that comes first ends the exchange with the connection; the
  upload hears `Failed(Fault::Other)`.
- A withdrawal on a body means the side above reads no more; `Discard`
  says to read and drop the rest, which a withdrawal cannot.
- The head's budget covers interim heads, rather than a count of them.
- An event's data streams: held whole it cost every connection a
  provider's largest event; a type that follows the data goes up at
  dispatch.
- Lines by lib's `Read::Line`, which stops at CR or LF: scanning to LF
  would hold a CR-only stream; following the last ending delayed mixed
  ones.
- Every byte read counts against the event, comments too; a blank line
  starts over, so a stream kept alive by comment blocks runs on.
- The reader does not decode UTF-8: its data goes to a decoder that
  refuses what is not; a `retry` past a `u64` is ignored.
- A response given before the body is read gives up the rest, unless
  the side above discards it: no streaming echo, which nothing pulls.
- The server reads the body only before its head goes and writes only
  after, so a demand below is a read or room, never both.
- A 100 (Continue) goes at the body's first read; the client still does
  not wait for one.
- A chunked reply to HTTP/1.0 goes to the end of the stream rather than
  being refused: the side above writes the same reply to either.
- The server writes `Date` on every head but a 100 and refuses one from
  above: none forgets it, none writes it twice.
- The writer writes no block that sets only an id or a reconnection
  time, and splits data at every line ending.

## In the code

- `skein-http`: `client`, `server`, `sse` (the reader, and `sse::Data`
  over a whole box) and `sse::writer`; `header` with its public
  predicates and `client::request_head_len` for a side writing fields of
  its own; `body`, the shared body reader.
- Step tests in `skein-http/src/tests/`.
- `skein/testing/skein-http-kit`: the reference reader of responses,
  requests and event streams.
- `skein/tests/http` (`skein-http-world`): a machine world per machine
  from a seed; transcripts of real peers' formats, responses and
  requests, each with its expectation; the stacked machines; memory
  under scenario ceilings; the fuzzy sweeps; and the fuzz targets
  `server`, `client` and `events`, with their seeds and dictionary.
- `skein/tests/protocol` (`skein-protocol-world`): both ends of an LLM
  streaming exchange, joined by bytes, under `skein-world`'s referee.

## Contracts

- [`wire.md`](wire.md): what the server and client fix on the wire
  beyond RFC 9110 and 9112, as a peer sees it.

## Open questions

- A pool of client connections per peer, who sets its size, and how it
  learns that an idle connection ended.
- Whether the client waits for a 100 (Continue) before its body: it
  would need an interim event and a read while the upload is idle.
- Whether the server's `waiting()` tells an idle keep-alive from a head
  that comes slowly, for a shorter deadline on the second.
- Unbuilt work: [`unbuilt.md`](unbuilt.md).
