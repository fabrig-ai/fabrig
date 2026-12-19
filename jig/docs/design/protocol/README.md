# jig's protocol layer

## Purpose

What lies between jig's domains and bytes: the components an application's protocol layers own to carry jig's vocabularies to the store, to workers, to LLM providers and accounts, and to clients; the configuration every process reads; and the service parts and reference service an application builds its processes from. It serves applications, temper first, and their operators. jig as a whole is [jig's map](../README.md); the domains it translates are [the domain's map](../domain/README.md).

## Ideas

- **Translation, nothing else.** A component turns bytes into jig's domain vocabularies and back, runs the timers and exchanges the domain asks for and its own deadlines, and says what happened. Every decision is the domain's.
- **Components, owned by the application.** Each is a child of a process's protocol layer, with its own limits, worst case and deadlines. The application's protocol layer owns them beside smith's, skein's and its connectors', and routes between them, io and its root, deciding nothing.
- **Sub-areas:** [the channel](channel/README.md), between the engine and its workers; [the store](store/README.md), skein-kv in the engine with transcripts and secrets; [the client's protocol](client/README.md), jig's messages, the clients' component and the default HTTP mapping; [the browser](browser/README.md), a browser's client and the application's server.
- **Service parts.** What every application's protocol layer writes alike ships as product code: hosts a service owns as fields and drives from `iterate`, taking values at `new` and handing their owner typed outputs; no trait, callback or setting that names an application. A part holding credentials shows none in `Debug`.
- **The reference service and binary.** `jig-test-service` composes the parts with written-to-be-copied routing, `iterate` and startup; `jig-test` is its `main`, which an application copies, smith's agent shell and agent modes included.
- **One process.** The engine and its workers on one loop, each with its own root and protocol layer, joined by in-process addresses over the same components and channel, in plaintext; a client reaches the server over loopback.
- **LLM accounts.** The accounts child decides; skein's accounts driver signs sources in, refreshes, signs out and lends tokens by generation; `jig-protocol-accounts` translates and holds the values lent. Sources are a sign-in, a key, a program (its login the program's own, on each host) or none.
- **Configuration.** One strict JSON document per process, read once before the loop, jig's part parsed by `jig-protocol-config` into plain values and checked whole; limits by profile and by name.
- **Periods.** The core keeps no calendar: a project's funding periods come from the application. The reference service's engine routing opens one period per seeded project at the first start.

## Invariants

- Secrets never reach a domain: a domain names a secret by number and generation; values sit in components' tables and the store's secrets' records, and are filled in where they leave.
- Kept before used: an account's record is durable before its token is lent, a key before the core sees its request, a credential's digest before the credential is answered.
- No secret crosses a network in plaintext: the workers' listener and a worker's engine address are loopback or in-process alone, and validity travels as durations, never times.
- Nothing is parsed in a domain: host tools' calls and runs' results are decoded, and answers rendered, in the engine's protocol layer.
- smith's payloads cross jig as smith's versioned bytes; the hub, the core and the client's domain link no smith crate.
- Start in order: configuration, the store, components, listeners, the core's restart, then decisions. A failed commit stops at once; a shutdown drains until nothing waits for a commit, then closes everything.
- Configuration is never re-read; a change is a restart. Unknown, missing or out-of-bound members refuse the start, naming their path.

## Edges

- **Reads** the domain's vocabularies ([domain](../domain/README.md), [engine](../domain/engine/README.md), [hosts](../domain/hosts/README.md), [people](../domain/people/README.md), [tasks](../domain/tasks/README.md)); skein's channel, codecs, JSON, key-value store, LLM connections, OAuth accounts driver and issuer, HTTP, TLS and io; smith's charter, transcript, channel, host half and agent shell.
- **Read by** applications, which compose the components, copy the reference service and binary, and write their own server, transport, sign-in, connectors, periods and presentation; and by [the client's domain](../client/domain/README.md), whose wire and transcript decoding are built here.

## Decisions

- Components, not references to copy, where the vocabulary is jig's: the hard parts (authentication, liveness, keeping secrets before use, decoding calls) are written once.
- Records from schemas with skein's generator, for the channel, the store and the client's wire.
- What is generic goes to skein, or smith for agents, before jig uses it: joined sockets, the accounts driver, the UI kit.
- The server, the transport and sign-in flows are the application's: jig owns credentials and reserves no path, since browser guards belong to the transport.
- Connectors' webhooks where the application routes them, on its own listener or its server, so a deployment may expose one origin.
- Workers are alike, configured the same but name and secret, every credential granted with the assignment; a program's login stays on its host.
- Templates and policies are settings the engine serves and never expands; configuration only gives their defaults.
- Configuration as strict JSON with no version: unknown fields refuse the start rather than being carried.
- The stock is sized from fabrig's own development with headroom; `small` is for tests alone.
- Crates named by layer, `jig-protocol-*` in the engine and workers, every client crate under `jig-client`.

## In the code

- Configuration: `jig-protocol-config` (`engine`, `worker`, `members`, `names`, `stock`), `jig-protocol-config-fixtures` (`small`).
- Channel: `jig-protocol-worker-wire`, `jig-protocol-engine-workers`, `jig-protocol-worker-link`, `jig-protocol-worker-agents` (`sources`, `route`).
- Translations: `jig-protocol-charter` (the core's charter into smith's), `jig-protocol-tools` (the core's host tools), `jig-protocol-transcript` (turns for the client).
- Accounts: `jig-protocol-accounts` (`host`, the table, moves), `jig-protocol-accounts-codec`.
- Store: `jig-protocol-store` (`host`) over `jig-protocol-store-records` and its codec crates.
- Clients: `jig-protocol-engine-clients` (`host`), `jig-protocol-engine-clients-http` (`server`, `bundle`), `jig-client-protocol-wire`, `jig-client-protocol-link`, `jig-client-protocol-http`.
- Reference: `jig/testing/jig-test-service`, `jig/testing/jig-test`; worlds in `jig/tests/one-process`, `jig/tests/conformance`, `jig/tests/protocol-accounts`.

## Contracts

- [`configuration.md`](configuration.md): reading the document, settings and fixed members, paths, files and secrets, starts, a worker's part.
- [`configuration-engine.md`](configuration-engine.md): jig's part for an engine.
- [`configuration-templates.md`](configuration-templates.md): templates.
- [`limits.md`](limits.md): profiles, overrides and startup checks.
- Schemas: [`moved-v1.schema`](../../../crates/jig-protocol-accounts-codec/schema/moved-v1.schema), a moved account's record; the member and limit tables, [`members.rs`](../../../crates/jig-protocol-config/src/members.rs) and [`names.rs`](../../../crates/jig-protocol-config/src/names.rs).

## Open questions

- What is asked for and not built, and the questions that await the user: [`unbuilt.md`](unbuilt.md).
