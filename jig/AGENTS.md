# jig

The kit for agentic applications; temper is its first application. Start from `jig/README.md` and `jig/docs/design/README.md`.

- **Every crate is step code,** except jig's test kits and the client's shells, which are ordinary Rust. No traits and no generic items in step code: a mechanism that must be generic, such as the journal (`jig/docs/design/rails.md, 1.2`) or the client's request table (`jig/docs/design/client/domain/root.md, 4`), goes into skein-lib before its jig consumer.
- **jig owns every invariant it promises.** An application's root only routes and translates (`jig/docs/design/rails.md, 1`); a change that would make it decide or order something changes jig's design, and corrects jig's map in the same change.
- **The core never depends on smith.** Only the charter's translation into smith's terms, a worker's agents part (`jig-protocol-worker-agents`), the client's decoding of turns (below its domain), and an application's roots that compose smith's agent capability, with their protocol layers, do. The hub, `jig-domain-host`, carries smith's payloads as bytes it never reads; it, the core and its children, and the client's domain and view link no smith crate. An application without agents never links smith (`jig/docs/design/README.md, 9`; `jig/docs/design/domain/hosts/hub.md, 8`).
- **No system is named in jig's code:** no forge, repository, branch, pull request, issue or git. Systems are an application's connectors.
