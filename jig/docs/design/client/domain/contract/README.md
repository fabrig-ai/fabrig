# The client and the engine

## Purpose

jig's API: what crosses between a party's client and the engine, at the level of the two domains, whatever transport carries it. An application's client writes against it to sign a party in, ask the engine to do things, and read and follow what it holds; an application adds its own requests, reads and subjects on the same terms. Its exact forms are contracts, listed below, and the client wire's schema.

## Ideas

- **Plumbing, in general form:** jig's primitives as operations (create, delegate, propose, withdraw, message, amend, cancel with a grace, release, stop, lift, move, decide, answer, take and hand back, mark seen, and the deployment's and project's own). No operation, document or subject names a shape of work: a chat and a goal are tasks with fields.
- **The keyed request:** everything that changes something is a request keyed by its client, checked against the party's role, committed, and answered once that commit is durable. A key sent again gets the kept answer; a name is a key the application gives for a request from outside it.
- **The compound request:** a short list of operations admitted in order and committed together or not at all, under one key with one answer.
- **Proposing is explicit:** a request beyond the party's authority is refused, saying whether a proposal of it could be accepted; `Propose` asks.
- **Templates** are data the client fills into an ordinary request; the engine serves them merged in `me` and never expands or checks one.
- **Documents per owner:** typed values about one subject each, jig's carrying jig's values and naming an application's as parts. `me` says who the party is; each object's document says what the party may do now (made, proposable, refused, with bounds) and what a decision will do.
- **Revisions:** a decision names the revision of what it decides as the client was given it; the engine refuses it if that moved.
- **Refusals carry facts,** never phrases: what lacked and by how much, which limit, what the object is now.
- **Reads** answer one document or page, decide nothing, need no key. **Task queries** are the one way to list tasks: fixed keys and orders, live then ended, each row a task line with an application's parts.
- **Watches are level-triggered:** a whole document when the subject changed since the last delivery, one in flight, nothing queued. A run's live text is the one stream, read from an offset.
- **Public documents:** records of their own a public party reads, naming projects and tasks only by public identifiers.

## Invariants

- Every request is answered once its decision is durable; an ordinary deciding request sent twice under its key is made once.
- A document reflects only committed, durable state; a read or delivery waits until what it reflects is durable.
- A client never computes authority: it shows the offer the engine gave, and the engine judges again when the request comes.
- A decision names the revision it saw, for every client and presentation alike.
- A watch keeps a mark, a window and digests, never a backlog; a slow client sees fewer deliveries and misses nothing.
- A credential is its party's: jig adds no "acting for".
- Each owner's records are versioned by that owner; a version not served is refused, typed, with nothing read, made or kept.

## Edges

- **Reads:** the engine's domain, which owes this contract its operations, documents and views ([engine](../../../domain/engine/README.md), [people](../../../domain/people/README.md), [tasks](../../../domain/tasks/README.md)); the client protocol, which carries it as messages and bytes ([client protocol](../../../protocol/client/README.md)).
- **Read by:** the client library and the views above it ([client](../client/README.md), [the client's domain](../README.md)); every application's client and its own records; an application's connectors, which make its parts, subjects and answers through the engine's root.
- **Dependencies:** the client's contract vocabulary shares no type with the engine; each end translates to and from the wire.

## Decisions

- Plumbing, not shapes: a shape of work is an application's template over jig's primitives, so a new shape needs no API change.
- Keyed requests answered once durable, rather than fire-and-forget: a client may resend safely and never sees state a crash would lose.
- Refuse beyond authority, never propose by default: nobody is asked by accident.
- Level-triggered whole documents, rather than event streams: nothing is queued or missed, and the engine holds no per-client backlog.
- One record, the task line, for every list, and a fixed set of query keys: a scan of bounded live tasks serves any conjunction, and the keys bound what marks a watch.
- Parts and cards ride on rows, so a page draws a list or an inbox with no read per row.
- A task's output is followed by watching its task's frontier and reading on, not by a stream of its own.
- Clients are not bridged across layouts: a client at another layout is refused at its hello and reloads.
- The transport is the application's; jig ships a default HTTP mapping it may use, wrap or replace.

## In the code

- `jig-client-domain`'s `contract` module: the client's vocabulary of asks, answers, refusals, documents, reads and watches.
- `jig-client-protocol-wire`: the client and public wires' records for both ends, from their schemas; `jig-client-protocol-link` translates them for the client.
- `jig-protocol-engine-clients`: the engine's clients' component, admitting requests, reads and watches and translating engine values to the wire; `-codec` its cursor family; `-http` the default HTTP mapping's engine end.
- `jig-domain-people` (keyed requests, sign-ins, roles), `jig-domain-core` (documents, offers, reads, refusals) and `jig-domain-views` (watches).
- `jig-client`: the client step machine and jig's words.
- Kits and worlds: `jig-client-test-protocol-wire`, `jig-client-scripted-engine`; `jig/tests/client-wire`, `engine-clients`, `client-protocol`.

## Contracts

- [`engine.md`](engine.md): parties and signing in, versions, what the engine's domain owes the client, and below the domain.
- [`requests.md`](requests.md): keyed requests, jig's and an application's, compound requests, proposing and templates.
- [`answers.md`](answers.md): answers, outcomes and refusals with their facts.
- [`documents.md`](documents.md): the documents, revisions, acts offered and a decision's effect.
- [`reads.md`](reads.md): reads, task queries and a project's waits.
- [`watches.md`](watches.md): subjects, delivery and a run's live text.
- [`cards.md`](cards.md): the inbox watched by project, its rows carrying cards and parts.
- [`parts.md`](parts.md): an application's parts on task rows and the ended group's mark.
- [`output.md`](output.md): a task's output, its processes, pages and following.
- [`public.md`](public.md): the public documents.
- Schemas: [`client-v45.schema`](../../../../../crates/jig-client-protocol-wire/schema/client-v45.schema) and [`public-v2.schema`](../../../../../crates/jig-client-protocol-wire/schema/public-v2.schema), with their bounds in [`client.bounds`](../../../../../crates/jig-client-protocol-wire/bounds/client.bounds) and [`public.bounds`](../../../../../crates/jig-client-protocol-wire/bounds/public.bounds).

## Open questions

- What was asked and isn't built, and the questions left open: [`unbuilt.md`](unbuilt.md).
