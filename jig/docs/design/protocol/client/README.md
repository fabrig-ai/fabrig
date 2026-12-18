# The client's protocol

## Purpose

What carries jig's client API ([the contract's map](../../client/domain/contract/README.md)) between a client and the engine as messages and bytes, whatever the transport: jig's records and their versions, exchanges and the one stream a client keeps, signing in, the small store's records, and jig's default HTTP mapping. It serves `jig-client` on one side, the engine's protocol layer on the other, and each application, which brings its own transport, sign-in flows, shells and wire for its own records.

## Ideas

- **Message:** one of jig's records, in an envelope naming its owner (jig or an application's family) and its version, with its credential as opaque bytes or none.
- **Exchange:** one record each way, answered once: a keyed request, a read, a watch's opening or closing, a stream gone, a sign-in's or an approval's message. A **batch** carries many reads, openings and closings in one exchange, each member answered as it would be alone, as it is ready.
- **Stream:** one per client, the engine's messages as they come. It opens with the hello (its name, the versions served, the heartbeat), then the layouts served and `me`; then deliveries, a run's text, heartbeats and watch ends, one in flight at a time.
- **Watch:** a subject and window named on a stream, answered by deliveries of the whole document, or `unchanged` where the client already holds it.
- **Layout:** a schema family's fingerprint. Versions are frozen per family; the client judges the layouts the hello names and stops sending what the engine can't read.
- **Credential:** a sign-in's number beside 32 random bytes; the engine keeps only its digest. jig's built-in ways to get one are the printed link, the local link, the asked link, browser approval and a service's credential; any other way is the application's flow, ended by a `Mint`.
- **Public read:** an exchange with no credential, answered the same to every visitor, which a caching proxy may keep.
- **Small store:** the client's kept requests and its stream's name, encoded with jig's wire, written before a kept request leaves.
- **Shell:** the application's loop around `jig-client`, with its transport, storage, clock and entropy on its platform.

## Invariants

- The envelope and the answer *version not served* read the same in every version and layout, and so does the hello alone.
- Every exchange is answered once; a keyed request or a read only once its answer is durable.
- At most one streamed message is in flight per stream: the engine keeps no backlog and coalesces a watch's changes meanwhile.
- No secret reaches a domain: the engine hands the core a sign-in's number, and a value a request carries is kept apart, named by a number, and never stored, logged or resent by the client.
- A kept request's exchange never leaves before its record is stored.
- A record past a bound is refused, never cut silently.
- No HTTP below the transport: neither the clients' component nor the client's link knows a path, a header or a cookie.
- A person's act always finds an exchange, at the client and at the engine, however long the engine holds that sign-in's reads.

## Edges

- **The client** ([its map](../../client/domain/client/README.md)): its request table, watches and sign-in states sit above the link; the link makes the table's envelopes and judges the hello.
- **The engine's core and people** ([the engine](../../domain/engine/README.md), [people](../../domain/people/README.md)): the component hands them decoded requests, reads, watches and sign-ins, and takes their answers and releases.
- **The store's secrets' records** ([the store](../store/README.md)): credential digests, service credentials, carried values and the public identifiers' key.
- **The browser** ([its map](../browser/README.md)): the guards, the cookie's reasons and the browser shell's loop.
- **skein:** its codec generates every record ([skein's codec](../../../../../skein/docs/design/data/codec/README.md)); its HTTP server and client, server-sent events, TLS and OAuth issuer carry the default mapping and the OpenID provider.
- **Applications:** temper's wire, transport and shells are built on these.

## Decisions

- Transport-agnostic messages, with HTTP an option: an application may wrap the default mapping or carry the same bytes another way.
- One stream per client, not per watch: a browser holds few connections to one origin.
- Records in general form: a chat is a `Create` from a template, not a record of its own, so a new shape of work changes no wire.
- Frozen versions, judged by layout: a client meets a layout change as a reload, never a record misread; converting for older clients is not built.
- jig owns credentials, the application owns the flows: one `Mint` covers OAuth, OpenID and directories without jig knowing them.
- Pacing by the transport's take, not by acknowledgements: a slow reader holds back only its own stream.
- A cookie outlives the sign-in: the engine alone decides what is live, so a renewal sets no cookie.
- A value a request carries is sent once: a second send could not tell a lost answer from a taken one.

## In the code

- `jig-client-protocol-wire`: jig's records for both ends, generated from its schemas.
- `jig-protocol-engine-clients`: the clients' component (exchanges, streams, sign-ins, approvals, the OpenID provider, public reads, translation to the core); `jig-protocol-engine-clients-codec` holds its cursor family.
- `jig-client-protocol-link`: the client's half toward its transport, inside `jig-client`.
- `jig-client-protocol-http` and `jig-protocol-engine-clients-http`: the default mapping's client and engine ends, with example guards.
- `jig-client-shell-native` and `jig-client-shell-web`: jig's shells.
- Kits: `jig-client-protocol-kit`, `jig-engine-clients-kit`, `jig-client-test-protocol-wire-codec`. Worlds: `jig/tests/client-wire` (decoders under fuzzing), `jig/tests/engine-clients` (the component against scripted transport and root), `jig/tests/client-protocol` (the client's stories through bytes, native shell to engine over HTTP).
- The freeze check: `client_layouts` in `fabrig-boundary`.

## Contracts

- [`wire.md`](wire.md): messages, the connection, keyed requests, reads, watches, the component's and the link's messages, their bounds.
- [`versions.md`](versions.md): frozen versions, layouts and how each end judges them.
- [`small-store.md`](small-store.md): the client's stored records.
- [`sign-in.md`](sign-in.md): credentials, the links, browser approval, services' credentials, renewal and signing out.
- [`openid.md`](openid.md): the component as an OpenID provider.
- [`public-reads.md`](public-reads.md): reads without a credential.
- [`default-http.md`](default-http.md): routes, the stream, the cookie, public reads and batches over HTTP.
- Schema files: `jig/crates/jig-client-protocol-wire/schema/` (`client-v45.schema`, `public-v2.schema`, `public-v2.fields`), its bounds in `jig/crates/jig-client-protocol-wire/bounds/`, and the cursor family in `jig/crates/jig-protocol-engine-clients-codec/schema/cursor-v2.schema`.

## Open questions

- What is asked for and not built, and the questions that await the user: [`unbuilt.md`](unbuilt.md).
