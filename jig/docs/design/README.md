# jig's design

## Purpose

jig is the kit for agentic applications: it runs an application's work, done by agents,
procedures and people, keeps that work in the application's store, holds it to the authority
each task was given, and drives external systems through the application's connectors. It aims
to be as flexible as an agent at a terminal and adds what such an agent lacks: work that
outlives processes and machines, many agents at once, rules no agent can loosen, and effects on
other systems made once. It serves the people and agents who write applications on it, temper
first, and, through them, the people who use those applications. `ops`, a small second
application, keeps jig from becoming temper's in disguise.

Its areas, one line each:

- [The domain](domain/README.md): the core, the connector contract, the root that composes
  them, LLM accounts, and the worlds that test them.
  - [The engine](domain/engine/README.md): the core whole, its children, its vocabulary toward
    the root, restart, runs and tools, settings and views.
  - [Tasks](domain/tasks/README.md): tasks, batches, lifecycle, holds, inboxes, proposals.
  - [People](domain/people/README.md): parties, their sign-ins, roles and requests.
  - [Hosts](domain/hosts/README.md): where runs run: the hub, on workers and in the engine.
- [The protocol layer](protocol/README.md): the components that carry jig's vocabularies to
  bytes, the configuration, the service parts and the reference service.
  - [The channel](protocol/channel/README.md): the link between the engine and its workers.
  - [The store](protocol/store/README.md): skein-kv in the engine, transcripts and secrets.
  - [The client's protocol](protocol/client/README.md): jig's messages, the clients' component
    and the default HTTP mapping.
  - [The browser](protocol/browser/README.md): a browser's client and the application's server.
- [The client](client/domain/README.md): how people and services reach the engine, the client
  root, the reference UI and their tests. (`client/` holds only this area.)
  - [The client library](client/domain/client/README.md): `jig-client` and its helpers.
  - [The client and the engine](client/domain/contract/README.md): jig's API between them.

## Ideas

- **Five primitives:** the task (what is asked), the executor (an agent, a procedure, a person,
  a job), the message (all a started task hears), authority (what a task may do, narrowed
  whenever it delegates) and the connector (an external system). Plans, coordinators, chats,
  goals and reviews are built from them; structure is the work's, not a workflow catalog's.
- **A kit, not a framework:** the application owns the top of every process. Its root domain
  composes jig's engine with its connectors and its own child domains and translates between
  them; its protocol layer, `iterate` and `main` are its own, as with any service on skein.
  Extension is composition: no traits, no generic items, no callbacks. A part of jig's that
  would decide for the application (a page, a path, a guard, a confirmation) is a default or a
  reference, never mandated.
- **The system:** people reach the engine through a client; the engine, one per deployment, is
  where work is decided and the store's only writer; workers, if any, host runs; agents are
  smith's, in the engine or one process per run on a worker; systems are what the connectors
  drive. The engine decides, hosts host, agents think.
- **The core** is the parent of tasks, authority, people, the fleet, accounts, briefs, notes
  and views. It routes among them, keeps the deployment's numbers, the runs in flight and their
  calls, and runs restart and the effect loop as scripts. The root's code grows with the
  application's connectors, not with jig's internals.
- **Rails, not boilerplate:** a child decides at once and never waits for durability; the root
  admits each event before any child changes, gathers one decision into at most one commit, and
  holds every output that someone outside could act on until its commit is durable. The barrier
  is skein-lib's `Journal`, generic over what it holds and the root's only way out; outputs that
  decide nothing and show nothing durable (a run's streamed text, read tools' answers) leave
  through one explicit, untagged door, so review finds each use.
- **Ordering belongs to the core:** restart is a script the core hands the root one step at a
  time (its own records, each connector restored, runs adopted, systems read afresh, the outbox
  settled, decisions opened); every effect is proposed, admitted against authority, recorded in
  the outbox in the same decision, and made only when the journal releases it.
- **Mistakes are loud:** each child declares its worst case per event and the root adds them
  along the route; a decision past what it reserved stops the engine. jig's conformance world
  runs an application's whole domain over jig's fakes, crashes it at every commit and fails
  commits, and its referee checks jig's promises from outside.
- **Connectors meet the engine through one contract,** `jig-domain-contract`: a declaration of
  kinds, and per capability what the engine asks and what the connector says up. Resources are
  paths with roles and holds, effects are keyed per connector, requirements are a connector's
  verdicts, topics carry news. A connector keeps its own state per task, keyed by the task's
  number; what the core orders but doesn't read it names by token and size.
- **Agents are optional,** in three shapes: none (procedures and people only, no smith, no
  accounts), in the engine (its own slots, a worker in its process), or on workers (a process
  per run, in the application's kinds of workspace). One hub, `jig-domain-host`, hosts every
  shape; a charter says which hosts may run it.
- **One client,** `jig-client`, with no view: it carries jig's primitives as plumbing and the
  application's families as bytes on the same connection; presentation, the server and the URL
  space are the application's, and jig's reference UI is optional.
- **The reference root is `ops`:** a small system for running services in production, on an
  observability and an infrastructure connector over one fake production, with agents meant to
  run in its engine, its client on the reference UI. It shares none of the shapes of an
  application that writes code (no workspaces, two connectors, a noisy event stream, effects on
  scarce shared resources that cost money), and it is the subject of jig's conformance world.
  Its root, its client root and their tests are written to be copied.
- **Crates by layer and prefix:** `jig-domain-*` for step code, `jig-protocol-*` for the
  protocol layer, test kits by their kind (`jig-test-`, `jig-fake-`, `jig-scripted-`,
  `jig-conformance`, `-kit`), worlds ending `-world`. Every crate that exists for the client is
  `<project>-client-{domain,protocol,<kind>}-…` under the base `<project>-client`; a crate that
  runs in the engine's process keeps the engine's name, even when it serves clients. An
  application follows the same rules under its own one-word name (`jig-ops-*`), never one of
  jig's layer or kind words; its service and binary carry its name alone.

## Invariants

- jig never names temper; skein and smith name no jig crate. Every crate is step code except
  the test kits and the client's shells, which are ordinary Rust; a mechanism that must be
  generic goes into skein-lib before its jig consumer.
- The core never depends on smith. The hub carries smith's payloads as bytes it never reads; it,
  the core and its children, and the client's domain and view link no smith crate. Only the
  charter's translation, a worker's agents part, the client's decoding of turns below its
  surface, and roots that compose smith's agent capability do. An application without agents
  never links smith.
- No system is named in jig's code: no forge, repository, branch, pull request, issue or git.
  Systems are an application's connectors.
- Nothing leaves the engine before the commit it follows from is durable; after a failed commit
  nothing leaves and the engine stops.
- The application's root only routes and translates: it never decides, orders or holds a map of
  who asked. jig owns every invariant it promises; a change that would make a root decide
  changes jig's design.
- An application composes the engine, never its children: no root, protocol layer or connector
  steps, holds or names a core child, so the core's invariants hold for every application.
- Matches on jig's vocabularies are exhaustive, with no `_` arm, so a new variant in jig breaks
  every application's build in one place; a change in jig reaches an application only through a
  new pin.
- The core never knows a connector's types, the application's records, or any wire format; a
  connector sees jig through the contract alone. The connector set is closed in each
  application, and nothing below the root knows any connector but itself.
- No effect without its verdict, and none past authority as it stands at the decision.
- jig's promises, checked by its referee in each application's own worlds: authority holds;
  every effect is made once as far as its system allows; recorded spend never passes a budget;
  dependencies come first and one writer holds a resource; nothing is lost or written over;
  what the engine holds is bounded.

## Edges

- **skein:** the code's rules, its
  [programming model](../../../skein/docs/foundation/programming-model.md) and
  [testing strategy](../../../skein/docs/foundation/testing-strategy.md); skein-lib's journal and
  request table; io, skein-kv, the channel, codecs, HTTP, TLS, OAuth and LLM connections; the
  [UI kit](../../../skein/docs/design/ui/README.md) the reference UI and shells build on. What
  jig needs generic goes into skein first, with jig as its first user.
- **smith:** [the agent](../../../smith/docs/design/README.md), its host contract, charter and
  transcript; jig ships no agent and builds nothing of its own into smith.
- **Applications:** temper's roots, protocol layers, connectors and clients compose jig's parts;
  `ops` is jig's own. What an application finds missing in jig is added to jig, with the
  application as its first user.
- **The repository's tools:** the gate's boundary checks, the lint profiles and the tiers that
  run jig's worlds.

## Decisions

- The barrier is a data structure, not policy, and the core may hold neither the application's
  records nor generic code, so the journal lives in skein-lib, generic as lib's containers are.
- Connectors are the application's children, so their writes pass the application's root
  whatever jig does; the rails make a root's mistakes (an early output, a split decision,
  admission after a change, restart out of order, an effect skipping authority) hard to write,
  loud when written, and caught by a test.
- Roots are copied from `ops`, not generated: step code has no generic items outside skein-lib,
  and with one shape and exhaustive matches, roots look alike and the compiler lists the arms an
  application fills.
- The conformance world is generic over the application, being ordinary Rust; the application's
  domain stays concrete.
- A missing place in the connector contract is jig's to add, since no root can add one; a second
  application tests the contract for that reason.
- What the core does not act on it does not hold: a connector keeps its own state per task, and
  the root puts outputs together from their owners' parts.
- Requirements are the connector's verdicts on its own facts, so the core holds one rule: no
  effect without its verdict.
- Workspaces are the application's: a connector says which resources a run needs prepared; the
  engine has none, by policy.
- `ops` runs its agents in its engine and has no worker, so it is the opposite of temper on
  every axis that could hide one application's shapes in jig's vocabulary.
- Client crates live under one prefix, so everything only a client needs sits together; jig's
  boundary check finds a client crate by its name's shape, by depending on one, or by having only
  client crates as users, and treats skein's UI kit crates (not its bundler) as client crates by
  name. An application's name is one word outside jig's layer and kind words, so a crate such as
  `jig-domain-client` is no application's client.
- The UI kit's crates are skein's; jig has no crate of its own for a terminal's presentation.

## In the code

- The engine: `jig-domain-core` (`Engine`, its routing and restart) over its children,
  `jig-domain-tasks`, `-authority`, `-people`, `-fleet`, `-accounts`, `-brief`, `-notes` and
  `-views`; its vocabulary toward the root, `jig-domain-core-vocabulary`; the connector
  contract, `jig-domain-contract`; the hub, `jig-domain-host`, and the link's values,
  `jig-domain-link`.
- The protocol layer: `jig-protocol-config`, the store's `jig-protocol-store*` crates, the
  channel's `jig-protocol-worker-*` and `jig-protocol-engine-workers`, the translations
  `jig-protocol-charter`, `-tools`, `-transcript`, accounts' `jig-protocol-accounts*`, and the
  clients' `jig-protocol-engine-clients*`.
- The client: `jig-client` over `jig-client-domain` and `jig-client-protocol-*`; the reference
  UI, `jig-client-view` with `-words` and `-codec`; the shells `jig-client-shell-native` and
  `-shell-web`.
- The reference application: `jig/examples/ops/` (`jig-ops-domain`, the reference root, its
  connectors `jig-ops-domain-observability` and `-infrastructure`, their shared numbers
  `jig-ops-domain-connectors`, and its client crates `jig-ops-client-*`); the reference service
  and binary, `jig-test-service` and `jig-test`, and jig's test application's client roots and
  shell, `jig-client-test-*`.
- `jig/testing/`: the conformance kit `jig-conformance` (`Harness`, `Application`, the referee),
  the fakes (`jig-fake-store`, `-workers`, `-parties`, `jig-ops-fake-production`), the test
  connector and the kits; `jig/tests/`: the worlds, one per child or component, `jig/tests/ops`
  and `jig/tests/conformance` for whole domains, and `jig-boundary`, the check of the crate graph
  and the source vocabulary.

## Contracts

Each area lists its own; jig's are wire and stored forms, the configuration an operator
writes, the client API and trust:

- Configuration and limits: [`protocol/configuration.md`](protocol/configuration.md),
  [`protocol/configuration-engine.md`](protocol/configuration-engine.md),
  [`protocol/configuration-templates.md`](protocol/configuration-templates.md) and
  [`protocol/limits.md`](protocol/limits.md).
- The store's records, keys, layouts, logs, transcripts, secrets, openings and checkpoints: in
  [the store's map](protocol/store/README.md).
- The channel's records, layouts and wires: in [the channel's map](protocol/channel/README.md).
- The client's wire, versions, sign-in, OpenID, public reads, small store and default HTTP
  mapping: in [the client protocol's map](protocol/client/README.md); the browser's serving
  and sign-in: in [the browser's map](protocol/browser/README.md).
- jig's API (requests, answers, reads, watches, documents, parts, cards, output, the engine's
  side and public reading): in [the contract's map](client/domain/contract/README.md); the
  client library's vocabulary, small store and sign-in: in
  [its map](client/domain/client/README.md); the reference UI's stored state,
  [`client/domain/view-state.md`](client/domain/view-state.md).
- People's identity, public reading and renewal: in [the people map](domain/people/README.md).

## Open questions

- Each area keeps its own in its map and its `unbuilt.md`; what spans areas, `ops`'s unbuilt
  stories and the questions its design left are in [`unbuilt.md`](unbuilt.md).
