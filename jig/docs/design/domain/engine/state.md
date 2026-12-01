# The core's state

What `Core` holds beside its eight children: its own state, in parts, one per concept, each owning what it keeps; how `Core::new` builds them; and how a route that spans concepts reaches them. This is `temper/docs/design/draft/jig-domain-api.md`, 10's "`Core`'s state is grouped by concept", and pays `jig/docs/development/debt/D003-core-one-object.md`.

## 1. Children and parts

- **`Core` is its children and its parts, and nothing else.** A child is a domain of its own crate (`README.md`, 3). A part keeps one concept of the core's own state (section 2), named for it: a type in the module of its concept, with its own `impl` there.
- **Built by their own constructors.** `Core::new` checks the configuration against its limits, as it does, then builds each child and each part by its constructor, from the configuration and the limits. It sets no part's field itself.
- **Hashed and printed whole.** Every part derives what `Core` derives (`Hash`, `Debug`), so a test that compares two engines' states by their hash still compares all of it.

## 2. The parts

Each line is one part: the concept, what it keeps, and the document that owns the concept's rules.

- **The configuration:** what the core is built with and reads, unchanged, until it stops: the build, the connectors with their declarations and who is asked by capability, the job kinds' bounds, the part kinds, the seed projects and owners, where the workers run, the charter's room, and the limits a read makes without its step's (`skein/docs/foundation/programming-model.md`, 10.1).
- **The numbers:** the deployment's numbers, committed as they are used (`README.md`, 3).
- **The decision:** what lives through one decision alone: its entrance, its clock, the judgements asked of connectors (`continuations.md`, 5; `vocabulary.md`, 2.5), and a party's key held for its verdict.
- **The lifecycle:** the restart script and where the engine is in its life: starting, open, a start's failure, the hosts' adoptions held through the start, stopping, settling, draining (`restart.md`, 1 and 5).
- **The store's figures:** the store's fill and census as it last reported them (`../../protocol/store/growth.md`, 1.2).
- **Hosting:** the hosts' module (`vocabulary.md`, 2.7).
- **Loads:** the store port's loads and their pacing (`decisions.md`, 1.3).
- **Flights:** what the core is owed and will resume, and the one index by a sender's own token (`continuations.md`, 1 and 2).
- **Settings:** the configured settings, the current and held revisions, the application's kinds, their restore and judging, proposals, projects' charter sets, and a change held for its verdict (`settings.md`).
- **Runs:** the runs in flight: their proofs and the ones kept aside, those restored and not yet reported, their transcripts' windows, the results held for them, their ending positions (`executors.md`, 1).
- **Calls:** the calls committed for each live task since its last committed turn, with the core's part of their answers, the parts kept and the answers settled (`executors-tools.md`, 1).
- **Preparation:** each live task's run preparation, keyed by its task: due tasks, contexts, brief sections and workspaces, credentials, attempts, what waits for notes (`preparation.md`; `briefs.md`, 2.2).
- **Waits:** the waits reported and their alarms (`waits.md`).
- **Effects:** what connectors' effects and resources leave pending: adoptions, resource roles, replies awaited, connectors still closing, projections, charter holders, relays (`../connectors-effects.md`, 1; `../connectors.md`, 8; `fleet.md`, 3).
- **Watches:** the subjects parties and the application watch, what changed since they were told, and the last value each document showed, so that a change marks it (`views.md`).
- **Projects:** the projects, their names, permission roles, template overrides and visibility, and their deletions (`../model.md`, 6.1; `../people/public-reading.md`, 2).
- **Erasures:** an ended task's erasure and its retention.
- **Public reads:** the public index and the reads waiting on it (`../people/public-reading.md`).
- **The inbox:** questions' activity, its census's progress and position, and the ended chats (`../people/README.md`, 5).
- **The application's requests:** the keys an application's requests hold and the one request held for its verdict (`../model.md`, 5).

## 3. Owning

- **A part's state is its module's.** Its fields are private to its module. Elsewhere, code reads a part through its methods and changes it only through them. A method may lend a shared reference to any of its members, and an exclusive one to an entry or to a member whose type has its own `impl` (the settings' current revision, the restart script, the loads), never to a container it holds: adding, removing or replacing an entry is the part's own method.
- **A part holds only its own.** No part holds another's state or a copy of it. What a part's method needs of another part, of a child or of the limits, the route that calls it passes in; a part's method takes no `Core`.
- **Routes span parts.** A route that reads or changes several parts stays where its kind of route lives (`README.md`, 3), borrows each part apart and calls each one's methods.
- **The configuration is read, never written.** Nothing changes it after `Core::new`.
- **The tests reach parts as they reach the core** (`../testing.md`, 4): through the parts' methods, a kit's set-up among them, by the tests' access.

## 4. Why

- **One place per concept.** With every concept's state in one object of a hundred fields, a change to one concept could reach code in any of seventy files, and no reader could see what a module owns (D003). A part's private fields put each concept's state, and every change to it, in its own module.
- **The children stay as they are.** Each is already a part with its own crate, state and step.
- **The numbers, the hosts, the loads and the erasures stay as they are:** each already was a type of its own, with its own `impl`, in its own module.
- **Turned down:** parts whose fields the whole crate may name, since a change to one concept could still reach any file; a part per route kind, since routes read several concepts and a concept is read by several routes; a trait or a generic part, which step code may not have (`skein/docs/foundation/programming-model.md`, 10.3); and cutting the core into crates now, which is the size check's later step (section 5).

## 5. Later

- **A split along the parts:** `jig-domain-core` stays over the library bound until it is cut along them (`tools/crates/design.md`, 3.1).
