# The core

## Purpose

jig's core, the domain layer inside an application's engine, is where work is decided. It keeps the live tasks, checks every action against authority, prepares agents' runs and jobs and places them on hosts, asks parties, tells the application's connectors what to make, judge and release, and computes what parties watch. It serves an application's root, which only routes and translates. Its tasks, authority, people and accounts children are mapped apart ([tasks](../tasks/README.md), [people](../people/README.md)); this area is the core around them, with its fleet, brief, notes and views.

## Ideas

- **The engine is its API.** `Engine` holds the core and nothing else. A root calls `Engine::new`, `step` and `fire` (one decision each), `finish` and `seal` at a decision's end, `due` and `next_deadline` under its admission, `idle` and `reclaim`. The vocabulary's `class` says whether an input is taken, new work or public. Inputs are an `Event` by port; outputs a `Request` by mark, then by peer: `Write` into the commit; `Ask`, `AskDecided` and `AskApplication`, hand-offs answered within the decision; `Held` until the commit is durable; `Now`, which decides nothing.
- **Children and parts.** `Core` is its eight children and its own parts, one per concept: settings, runs, calls, preparation, loads, flights, watches and the rest. A part's fields are private to its module, and a part holds no other part's state.
- **A flight** is an answer the core is owed. All flights live in one slab, and a flight's id, which carries a generation, is the one reply token: for children's answers, connectors' judgements and `Resume`. An answer lands only on a flight of a kind it can resume; any other answer is stale.
- **Loads.** Ended tasks, transcripts, history and notes stay in the store, read by held, paged loads the engine paces.
- **Decoded at the edge, fenced in the engine.** The protocol layer decodes all a host sends before the engine sees it. The fleet admits a call only from its task's live attempt. A staged call is taken up through its connector's `requests` capability, or forgotten.
- **A run's preparation is the engine's pipeline:** `Timer::Activate` activates a due task. Its brief and its workspaces are planned with its connectors, one plan and one workspace per connector. The claim asks each workspace's connector to take what it holds, checks the engine's facts again and commits; the root puts the claimed run together.
- **Briefs** are built from sections: the core's typed ones, its charter's documents and its connectors' planned ones, each within a budget. A missing required section fails the brief, and the failure's fate decides the task. Optional ones settle at seven eighths of the deadline; a cut says how much.
- **Notes** are hints agents pass on, kept by scope: the deployment, a project, a goal (a chat's or a standing task's own among them), a resource pattern, a person's own. A brief carries an index; `recall` reads the entries. A note is written whole or by line ranges, against the revision it read.
- **Transcripts** are their task's, committed turn by turn as bytes the core never reads. A run resumes its current window only on the endpoint it ran on, else starts fresh with its tail.
- **The fleet** places runs and jobs on workers' slots, fences attempts, relays calls and messages, and keeps a lost worker's runs for a grace.
- **Waits and views are computed, never stored.** A wait has a kind, a *since*, and a bound or a reason for none. Watches are level-triggered and marked by commits. Task queries scan the live tasks and read ended ones through the store's indexes.
- **Settings** are the binary's defaults with the store's changes over them: charters (with overlays, and a project's own by name), templates, policies, rules, models, providers, workers and an application's kinds. A change is one decision making a revision; a task's runs read their charter from the task's revision.
- **A restart is the core's script:** its own records, each connector restored, links, the sweep, the store's switch, the wires, the runs adopted, then open.

## Invariants

- A decision commits once, whole across families. Nothing it decides (an effect, an assignment, an acknowledgement, an answer, a relay, a read) leaves before that commit is durable. A failed commit stops the engine.
- The store is the engine's alone, and its order of commits is the truth. No record links ahead of what it names.
- The core holds live work only, and nothing grows with history. A task, party, run or watch past its limit is refused at its entrance, saying why.
- A call that changed state is committed and answered once, however often it is asked. Every start and adoption ends once.
- A brief's failure reason is fixed words, plus at most a task's number, so it carries no run's words and no secret.
- A worker is admitted by its name and the SHA-256 of its secret, compared in constant time. An unknown name, a withdrawn one and a wrong secret are one refusal. A worker with no digest is admitted only on an in-process listener. No provider setting holds a secret.
- A note never widens what a task may do. A task's authority is never pinned to a revision; its charter is.
- A start refuses a record it can't read or link, and rebuilds derived state. Watches start empty.
- The core never depends on smith and names no system.

## Edges

- **The root** ([jig's map](../../README.md)) owns the journal, routing and translation. It feeds `Event`s, routes `Request`s by mark and peer, and puts claimed runs together.
- **Connectors** speak by capability in `jig-domain-contract`'s values; hosts' links arrive as `jig-domain-link`'s.
- **The protocol layer** encodes the store's records, decodes calls by `jig-protocol-tools` and `jig-protocol-charter`, runs the workers' component (`jig-protocol-engine-workers`), and reads configuration.
- **Parties** read and watch through the clients' component; hosts are the [hub's](../hosts/README.md).

## Decisions

- Preparation is inside the engine, not the roots: three roots had done it three ways.
- One slab of flights, not a table per kind: a token tried against a second table can resume the wrong work.
- Decode, then fence: no round trip to the protocol layer mid-decision, at the cost of decoding a stale attempt's call.
- `finish` and `seal` are two: only the root knows when its hand-offs are done, and sealing waits for the last outputs to be routed.
- A plan is an operation that ends later, asked of every connector that serves sections.
- A workspace its connector can no longer take pauses the claim rather than being cut: a run goes with all of its workspace or not at all.
- The hosts' port carries the link's own values: an engine type would copy them field for field.
- An overlay over a charter's default, rather than a copy, so each release's improvements still reach the deployment.
- Parts with private fields, rather than one hundred-field `Core`, traits or a crate per part now.

## In the code

- `jig-domain-core`: `Core` and `Engine` with its functions; its routes by kind, the start, runs, settings, documents and reads; stored records and run proofs.
- `jig-domain-core-vocabulary`: what crosses the core's edge, with one module per child.
- `jig-domain-brief`, `jig-domain-notes`, `jig-domain-fleet`, `jig-domain-views`: the capability children.
- `jig-protocol-transcript`, `jig-protocol-tools`, `jig-protocol-engine-workers`: a brief's tail, jig's tools, workers' admission.
- The world: `jig/tests/core`, where every story ends with a cold restart; the kit `jig/testing/jig-core-kit`.

## Contracts

None of its own. The forms it crosses are held by schema files:
[`core-v6.schema`](../../../../crates/jig-protocol-store-core/schema/core-v6.schema),
[`worker_wire.maps`](../../../../crates/jig-protocol-engine-workers/schema/worker_wire.maps),
[`charter.maps`](../../../../crates/jig-protocol-charter/schema/charter.maps).

## Open questions

- How many commits may be in flight, and whether the store should take decisions waiting together as one commit.
- Unbuilt work and the questions awaiting the user: [`unbuilt.md`](unbuilt.md).
