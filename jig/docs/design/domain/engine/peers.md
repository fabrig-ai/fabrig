# The engine's other peers

2026-11-30. What the engine hears from and says to its parties, its accounts' component, its application and itself, and what a root puts together for its hosts, beside the store's, the connectors' and the hosts' ports (`vocabulary.md`, 2.4 to 2.7). It carries `temper/docs/design/draft/jig-domain-api.md`, 5.3 to 5.6. With these, every input a root gives and every output it routes crosses a port, so the pass-through goes (section 7).

## 1. The parties' port

- **What a party says** arrives as `In::Party(..)`, decoded by the clients' component from a client's request, as the core's events were: a sign-in for an identity the application verified, with its expiry on the wall where the application caps it; who holds a sign-in; a sign-out; a party's act with its key and what it carries (`../operations.md`, 1); a read (`../operations.md`, 4); a watch of a subject or of a run's text; an unwatch; a delivery or a stream's piece taken; and a public read (`../people/public-reading.md`, 10).
- **What the engine says to a party** leaves as `Peer::Party(..)`, held or now as the core marks it (`decisions.md`, 1.2): a party's reply, a read's answer, a watched subject's document, a watch ended or refused, a sign-in refused, a run's text (now), an ended task's result for its person requester, a need arrived, a carried value unused, a source signed out, a public read's answer, and an application's subject delivered, its watch ended and an application request's outcome, which the root puts together with the part its connector keeps (`../root.md`, 7).
- **An application's own requests, subjects and reads** cross as a party's acts, reads and watches naming their connector (`../operations.md`, 1; `../connectors-facts.md`, 1.5). A root that prepares an application's subject or value before the core sees it, as `ops`'s and the test root's do, gives the party's act, read or watch once it has, as it gives the core's event today.
- **Admission keeps today's classes** (`vocabulary.md`, 2.5): a sign-in, an act, a read, a watch and a public read are new work, a public read under the public watermark, and what ends or takes what was admitted finishes admitted work, until one class per input (`temper/docs/design/draft/jig-domain-api.md`, 4.4).

## 2. The accounts' port

The accounts' component's events and each generation of an application's credential granted arrive as `In::Account(..)` (`../accounts-sources.md`, 2; `README.md`, 6.1), and the accounts' requests to the component leave as `Peer::Account(..)`, now: a component's request, a signing, a closing. Both are the accounts child's own values, as the core's events carried them; a usage read, a list or a grant the engine routes to its hosts, as today. Admission keeps today's classes.

## 3. The application's port

- **What the application says** arrives as `In::Application(..)`: a project's period, checked against the core's policy; stopping and settling (`restart.md`, 5); a project's charters installed (`project-charters.md`); a recipe's move; the deployment's acts the application makes itself, an act, a person's task in no project and a recurring procedure (`../operations.md`, 1; `../people/acts.md`, 3); and the application's own reads of its notes, an index and a recall.
- **What the engine says to the application** leaves as `Peer::Application(..)`, beside the start's (`vocabulary.md`, 2.6): a project made, drained and restarting with its wait, held; a brief failed for its log, a restore refused, a recipe moved, a charter set refused, the notes' answers and a request it made for a connector refused, now; the answer to a deployment's act the application made, held; and the settings its service applies itself, workers' admission, providers' configuration and the models' catalogue, now, each at its place among the decision's outputs.
- **A deployment's act answers where it came from:** one the application made, by `Peer::Application`; one a connector said up, to that connector under its key (`vocabulary.md`, 2.5).
- **Admission keeps today's classes:** a period and an act are new work; stopping and settling are always taken (`restart.md`, 5).

## 4. What a root puts together for a host

- **The hosts' port's other half** (`vocabulary.md`, 2.7): what the engine asks its root to put together for a host leaves as `Peer::Hosting(..)`, held or now as the core marks it: a claimed run to put together with its connectors' parts (`preparation.md`, 5), held; a call's answer to render, held where its part is recorded and now where it is not (a run's read, an effect's wait, a settled call refused, a note busy, `decoding.md`, 7); and an assignment dropped for a run its host never started, now. The root gives back what it put together or rendered as `In::Hosting`, as today.
- **What a root makes for a run from its own state** crosses as `In::Hosting` too: a run's act or read for a call its application translates with its root's state (`../operations.md`, 1); a named call's answer its application decided (`decoding.md`, 3); and an offered topic subscribed for a call, its read resources named. Each finishes or makes work as its event does today.
- **A run's guides,** decoded at the edge, arrive by the run's link as `In::Host`, and the engine fences them by the run's attempt, as the root's check of the attempt fences them today.
- **An effect's answer deadline** is the engine's own timer (`vocabulary.md`, 2.1), fired by `fire` on the wall clock as finishing work; no root arms one.

## 5. What a connector says of jig's work

- **By the connectors' port, by its number** (`vocabulary.md`, 2.5): what a root says today for a connector it translates in the root reaches the engine as `In::Connector(..)`, at the same place among the root's inputs: subjects marked changed, an effect started, a projection settled, a procedure's waits, a procedure woken, and a topic's news, each by the `Up` its capability has.
- **A connector's own operations on jig's tasks,** which temper's forge and `ops`'s observability make in their roots from the roots' state, are cases of the capability their subject belongs to: a task held, with the source the connector names or none; a failed task's holding kept for its root; a writer slot taken for an outbox entry and freed; a task's interest in a topic subscribed and removed; a task's tree cancelled, failed, released or rehomed in the deployment's name; a repair or a follow made, and its refusal; an application request's core part; an adoption's answer and its collaborators. None names a child's event: each is the connector's in the contract's values.
- **Same effect by construction:** each reaches the handling the root's event reaches today, with its admission class, its checks, its reply and its order, so moving it changes no behaviour. What only a root's own state can judge, the root judges before it speaks, as today, and a root that steps the engine inline to read back what it did still does. A value one of these carries that only a core child named moves down into the contract, the child re-exporting it, as the operations' values did (`../operations.md`, 6).

## 6. The engine's own continuations

- **One opaque continuation,** `Peer::Resume(Resume)`, held, which the root feeds back as `In::Resume` once the journal releases it, always taken (`vocabulary.md`, 2.6). It carries what the core asks back after a commit: the start's continuations, a host's (`vocabulary.md`, 2.7), and a public read's wait, which the engine rechecks against the commits since (`../people/public-reading.md`, 10). No root reads one, steps the fleet with one, or keeps a callback of its own.
- **Tokens are the engine's,** each kind in a range of its own, so a root routes one peer and reads nothing. A token the engine no longer holds is dropped, and a cold start drops what the journal held.

## 7. The pass-through gone

- **Nothing crosses `In::Core` or `Out::Core`,** so both go, and with them every root's arm for the core's vocabulary (`vocabulary.md`, 2.2).
- **The core's own vocabulary stays inside it** until the core makes the ports' values itself (`vocabulary.md`, 3): what remains of `Event`, `Request`, `Ask`, `Held` and `Now` moves from `jig-domain-core-vocabulary` into `jig-domain-core`, the inputs its step and children make for themselves and the requests its engine turns into the ports' values. No root, protocol layer or kit routes it; a kit, a world or a test that steps the core with one of its own events reaches the core's step through the access (`vocabulary.md`, 2.3), as it reaches the core's other entrances.
- **Each port owns its values:** a record that crosses a port is that port's, and the core's vocabulary carries it whole where the core makes or takes it, so no concept has two types.
- **Nothing stored or sent changes.** The ports are in-process; every record, key, layout and wire stays as it is.

## 8. Why

- **By peer:** each root routes each peer one way, to the clients' component, the accounts' component, its service, its hosts' renderer or back to the engine, and reads none of the engine's cases to decide where one goes (`temper/docs/design/draft/jig-domain-api.md`, 4.2).
- **Today's records, moved:** each port's values are the records the core's events and requests carried, so every root, protocol layer and test moves by envelope, and nothing they mean changes.
- **The deployment's acts by their maker:** an act's port names who made it, and its actor decides how it is checked, as today (`../operations.md`, 1), so the same act from the application and from a connector is checked one way and answered to its maker.
- **A root's rendering as the hosts' port's:** a call's answer is rendered by the application's own renderer, which only the root holds, so the engine asks for it as it asks for a claimed run to be put together, and takes the bytes back as it does today (`decoding.md`, 7).
- **A connector's operations on the contract,** not the core's events: the contract is what a connector may rely on (`temper/docs/design/draft/jig-domain-api.md`, 6.7), and a root that steps a core child is how roots came to reach into the core.
- **The core's vocabulary inside the core:** once no root names it, it is the core's working vocabulary, and the vocabulary crate holds only what crosses the edge.

## 9. Later

- **The core making the ports' values itself** (`vocabulary.md`, 3, *The engine as the API*): its steps queuing the engine's outputs, so that its own `Event`, `Request`, `Held` and `Now` go with the access.
- **The public reads' cap** goes with admission (`temper/docs/design/draft/jig-domain-api.md`, 4.4): the cap temper's root and the test root keep on public reads in flight stays theirs, with their public watermark (`vocabulary.md`, 3).
- **Children's values at the edge:** a party's reply, the accounts' events and requests and a deployment act's outcome are the people and accounts children's own values, crossing whole until the children are private (`temper/docs/design/draft/jig-domain-api.md`, 10).
