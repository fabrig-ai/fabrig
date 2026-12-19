Contract: who a party is to jig's engine, how its client is versioned, what the engine's domain owes the client, and what crosses below the domain; applications' clients, their sign-ins and their transports depend on it.

# The client and the engine

What crosses between a party's client and the engine, at the level of the two domains, whatever carries it. The requests, answers, documents, reads and watches are this area's other contracts, listed in its map, [`README.md`](README.md). The messages' forms are the client wire's, [`client-v45.schema`](../../../../../crates/jig-client-protocol-wire/schema/client-v45.schema).

## Parties and signing in

- **Who:** a party is known by an identity: a provider's number and a subject there, with a login and a name for display. The domain sees an authenticated identity and the kind of party it is.
- **jig owns credentials, not sign-in flows.** It mints a credential for an identity, verifies a presented one to its party, expires it, and revokes it, a party's sign-out included. A request presented with a valid credential is that party's, and everything after is checked by their role and authority.
- **Its built-in ways of signing in:** a printed link's one-time secret, on a loopback listener, for one person's machine; an asked link, a fresh one a person's signed-in client asks for that person's browser, signing in the asker's own party no longer than the asker; a service's credential, issued when an owner makes the service; and a sign-in approved by a signed-in browser for that browser's own party: a client asks, the browser approves the ask's code by its cookie alone, and only the client holding the ask's secret takes the sign-in, on a loopback listener too.
- **Every other way is the application's sign-in:** its own flow, which verifies the identity and then asks the engine, from the server's side, to mint a credential for it. A mint is refused unless the identity's provider is of kind application. The application decides how the credential travels to its client.
- **jig adds no "acting for."** A program relaying a person's decision holds that person's own credential, and its request is the person's, naming the revision it showed them.
- **A sign-in is numbered:** every request, read and watch carries its credential below the domain, which hands the domain the sign-in's number. The engine refuses one whose sign-in has ended as signed out.
- **`me` says who the party is,** so a client never decides it from what it kept.

## Versions

- **Each owner's documents and requests are versioned,** jig's by jig and each application's by the application, and every message names its owner and version.
- **The engine serves a range of each owner's versions,** which the stream's hello states first, then each owner's layout fingerprint, then `me`. `me` carries no range. A client at another layout is refused by name at its hello: clients are not bridged.
- **A version not served is refused with a typed answer** naming the owner and the ranges served, with nothing read, made or kept; a read and a watch alike.
- **One jig pin:** in an application, `jig-client` and the engine come from one jig pin, so they agree on jig's records unless the engine was updated under a running client. A change to the plumbing moves jig's wire layout, not its version.

## What the engine's domain owes the client

- **The plumbing operations** of [`requests.md`](requests.md) for parties, each checked against the party's role and pool; the compound request, its operations admitted in order and committed in one decision; proposing explicit, a party's proposal naming them as proposer; a party's root with someone to escalate to.
- **Keyed requests answered once durable,** an ordinary deciding request made once and its answer kept for the retention; an application's keyed requests admitted and kept alike, told apart by a digest, judged as the party's where they ask the core for something.
- **A task's fields** carried as data: its label, flags, retention class, last activity and what it waits on, computed; `AsAllowed` resolved at admission and answered.
- **Read positions** over results and conversations, kept for tasks with a conversation.
- **Templates served, never expanded:** the configuration's templates and each policy's overrides, merged in `me`; an override naming no template refused when the policy is changed.
- **Credentials minted on the server's word,** for an identity of an application provider.
- **Refusals with facts,** as [`answers.md`](answers.md) lists them.
- **Revisions** of holds, specs, person tasks, notes and placed holds, in their documents and in the decisions that name them; **acts offered** in each object's document, with bounds, and a decision's effect as data ([`documents.md`](documents.md)).
- **`me`, and the inbox across projects:** needs counted exactly, updates up to a limit.
- **A task's activity kept in commit order,** a party's words as written, so a conversation reads whole.
- **The reads of [`reads.md`](reads.md),** their answers held until the last commit made is durable; **level-triggered views** with the subjects of [`watches.md`](watches.md), a run's text by turn, retry and offset, and an application's subjects through the same watches, each naming its scope and window.
- **A watch is not a keyed request:** admitted on the sign-in and role, it keeps no answer.
- **The party's LLM accounts:** their requests admitted from parties, a sign-in answered with its address and ended on the `accounts` watch, a key named by the request that carried it, the accounts' bounds and the providers' rules refused with their facts, and each account's sources, states, uses and terms' facts in the accounts and deployment documents.
- **A task's LLM choice,** given at creation and changed by amendment for the next run, each member it leaves taken at the run's check from its charter, within the authority's models; the models a party may choose, in `me`.

## Below the domain

- **jig's messages, transport-agnostic:** a keyed request, a read, opening and closing a watch, a stream's end, signing in and out, each answered once, each naming its owner and version, each with its credential as opaque bytes; and one stream per client, carrying every delivery tagged with its watch. The clients' component, `jig-protocol-engine-clients`, takes and answers them, and knows nothing of HTTP, paths, cookies, hosts or server-sent events.
- **The transport is the application's:** HTTP, a local socket, or an in-process channel. jig ships a default HTTP mapping, both ends, which an application uses, wraps or replaces.
- **The credential is checked below the domain:** the clients' component verifies it against its digest and hands the domain the sign-in's number.
- **A carried value is taken out below the domain:** a key a request carries is kept in the secrets' store by the clients' component before the domain sees the request, which names it by the request alone.
- **`jig-client-protocol-wire`** encodes jig's messages and documents for both ends from one schema; each application's own wire crate does the same for its own.
- **Turns cross as their bytes,** inside activity lines, decoded by `jig-protocol-transcript` in the client's link.
- **The application's server keeps** a credential from being used across sites and out of its logs, and serves its own pages and bundle, which jig never serves.
