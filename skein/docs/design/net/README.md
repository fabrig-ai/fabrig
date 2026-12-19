# skein's network protocols

## Purpose

The transports and protocols skein's services speak to other processes: TLS over a socket, one connection's socket and its optional TLS, HTTP and server-sent events, framed application channels, Web Push and MCP. Each is step code a protocol layer stacks between io and its own machines; skein's forge, OAuth and LLM connections, smith's host and agents, jig's engine and workers, and temper's engine and `ctl` stand on them.

## Ideas

- **A stream machine:** each piece speaks lib's stream on both sides: it reads by demand, writes within the room granted, keeps no timer, and says what it waits for. Its owner keeps time, policy and the streams' lives.
- **The TLS client** (`skein-tls`): rustls's unbuffered connection, ciphertext below and plaintext above, which the side above cannot tell from a socket. It reads a record at a time, only for a demand, and seals each `Send` into records in the step that takes it. Two faces, picked at construction: the classic one, whose demand joins a read and room; and the native one, with independent output on both sides, for a side above that writes while its read waits, which no service stacks yet.
- **The exception:** rustls and ring are the only step code from outside skein, and the only code that is not deterministic. The signatures other parties check (RS256, ES256) and the Web Push seal live in `skein-tls` too, so ring stays behind one crate.
- **The link** (`skein-link`): one socket and its optional TLS, held by value under a protocol layer's HTTP client: the handshake, a whole body uploaded within each grant of room, and a bounded close. A graceful close sends `close_notify`, then closes the socket; an abort sends nothing, at once.
- **HTTP and server-sent events** (`skein-http`): their own sub-area, [the HTTP map](http/README.md).
- **The framed channel** (`skein-channel`): generic over an application's schema (magic, one frozen version, kinds) and codecs. A fixed header, an opening that compares no version but exchanges an opaque credential and each side's terms, one frame read per owner demand, frames measured and queued against an output cap, and a last word.
- **Web Push** (`skein-push`): the bytes of a push request, sealed for a browser's subscription and signed with the service's VAPID key, and the answer's status classified; connecting and the exchange are its owner's.
- **MCP** (`skein-mcp`): the Model Context Protocol's messages for a server, both eras on one stream, with no transport and no policy, and a line splitter for standard input.

## Invariants

- Only `skein-tls` depends on a crate from outside skein; the rest depend on lib, and on io (the link), `skein-tls` (the link, Web Push) or `skein-json` (MCP).
- Only ring's draws from the kernel are not deterministic, so the simulator and the protocol worlds run in plaintext, and TLS is tested alone, against rustls's own server in memory.
- A TLS truncation is never an end; after a failure TLS sends nothing more, not even an alert.
- Every buffer is bounded, by limits checked at startup or by fixed constants, and each machine's entry point emits a bounded number of outputs, which its owner reserves first.
- A channel's frames, bodies and credential, a link and its upload, and a push's sealed request print their lengths, never their bytes; a subscription's `auth` never prints.
- A read is a demand: TLS reads nothing ahead of one, and a channel reads one frame per owner demand.
- A link makes at most one io request per move, and what TLS wrote goes below before anything TLS said is acted on, so `close_notify` reaches the socket before its close; a TLS close that has not reached it by `close_timeout` is aborted.
- A channel's owner hears closed once, with why, save the cells `unbuilt.md` lists; once it finishes or refuses, nothing more is sent.
- MCP writes nothing for a call after its cancel, and every line within its bound; the layer's own answers are proved within it at the start.
- A push is sent at most once: it is not idempotent.

## Edges

- **Reads:** lib's streams, `Env` and bytes; io's sockets (the link); `skein-json` (MCP). The shell reads the roots a service trusts and hands them over as DER.
- **The link** carries skein's forge connections, forge setup, OAuth accounts and LLM connections. OAuth's ID tokens and issuer keys, and the forge's GitHub App tokens, use `skein-tls`'s RS256.
- **The channel** carries smith's host and agent protocols and jig's engine and workers; their owners encode bodies with the codec ([the codec's map](../data/codec/README.md)).
- **Web Push** is temper's engine's, its subscriptions' endpoints read by temper's client tools; MCP is smith's MCP server's and `temper ctl DIRECTORY mcp`'s.
- **Harnesses:** `skein-tls-fixtures` (test certificates and keys), `skein-tls-kit` (TLS worlds' server, driver and meter), `skein-fake-channel` (a scripted peer for services' worlds), `skein-fake-push` (a push service).

## Decisions

- ring, not aws-lc-rs: it builds without cmake or std, and is pure enough to pin.
- The handshake starts with a request, not with the client, so `Client::new` draws nothing and the step that starts it reads the wall its certificates are checked at.
- No read ahead of a demand, and room for the side above joined to the read: a read stated alone holds the demand an upload's room needs, and client and server wait for each other.
- What TLS owes goes first, in front of the side above's records within the grant held, never on a grant of its own behind it.
- No coalescing: holding plaintext back would need a timer or a flush the side above asks for.
- A read that crosses the end stays outstanding, as io's does, so a side above that works over a socket works over TLS.
- No session resumed: a cache would be state shared between connections.
- A server's name reads back as a DNS name or an IP address, never as text, so an owner writes addresses in one form.
- rustls's debug assertions are off in every dev build: one aborts a half-closed connection on a peer's corrupted record.
- The link is a concrete protocol-layer piece, no machine, no trait and no HTTP; deadlines but the close's, and lifecycles, stay its owners'.
- OAuth accounts reads the link's `encrypted` to pump at once when it isn't, not only for sizes: removing it retimes requests, and the user left it so.
- The channel compares no version: bodies are a frozen wire whose layouts are named by fingerprint, so an owner judges a peer's layout and may accept with the peer's table.
- The channel keeps no timer: the owner arms the opening's deadline, keepalive, silence and stall from what the machine says it waits for.
- The channel's own frames have room of their own, so a refusal, an `Unsupported` and a ping always fit; a refusal displaces what is queued.
- A push is one record: RFC 8188 allows more, which no push service accepts; and a push is never retried.
- MCP routes each request by its protocol field, so both eras share a stream; every server serves all five revisions, and lists its tools in one page.

## In the code

- `skein-tls`: `client::Client` and `client::native`, `Config`, `Name`, `client::Limits`; the signature and seal functions. `skein-rustls-std` names native rustls for it.
- `skein-link`: `Link`, `Upload`.
- `skein-channel`: `Machine`, `Schema`, `Limits`, `Control`.
- `skein-push`: `seal`, `answer`, `Endpoint`, `Vapid`.
- `skein-mcp`: `Server`, `Splitter`.
- Worlds: `skein/tests/tls`, `skein/tests/link`, `skein/tests/channel`, `skein/tests/mcp`.

## Contracts

- [`tls.md`](tls.md): what TLS trusts and refuses, the signatures and the seal, and the exception.
- [`channel.md`](channel.md): a framed channel's wire.
- [`push.md`](push.md): Web Push's request and answer.
- [`mcp.md`](mcp.md): MCP's messages as skein serves them.
- HTTP's are in [its map](http/README.md).

## Open questions

- What is asked for and not built, and the questions that await the user: [`unbuilt.md`](unbuilt.md).
