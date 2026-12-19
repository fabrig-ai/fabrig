# jig's client

## Purpose

How an application's people and services reach jig's engine: the client an application holds,
the client root it writes around it, jig's optional reference UI, and how all of it is tested.
Its two sub-areas are areas of their own: [the client library](client/README.md), `jig-client`
and its helpers, and [the client and the engine](contract/README.md), the API between them.

## Ideas

- **The stack,** top down: the presentation (the application's: routes, screens, words, look,
  confirmations, drafts, home and navigation); jig's optional helpers and reference UI; the
  client; the transport (the application's, with jig's default HTTP mapping to use or replace);
  jig's API; the engine, with jig's clients' component.
- **The client,** `jig_client::Client`, is a step machine the application holds as a component:
  the link, watches and reads by handle, keyed requests through skein-lib's request table, work
  kept across a restart, and the application's families as bytes. It emits jig's messages,
  never HTTP, and never calls the application.
- **The client root** is the application's top-level client domain. It holds the client beside
  its own children (each owner's client side, its presentation) and has one shape: a child's ask
  into the client, the client's requests out in its order, and what the client tells routed to
  the child its handle's or key's asker names. An iteration's steps end in one `settle`, so what
  they bring leaves in one batch.
- **Owners** are the children that keep values, name nodes or ask the client, each numbered by a
  `u16` in one enum the application's engine root and client root share; a connector's client
  side takes its connector's number. jig's own is 65536, one past every `u16`.
- **Parts and slots:** jig's documents name an application's values by reference, as parts; the
  part's owner reads them through the application's own subjects and fills the slot a page or
  card leaves. **Families** are an application's kinds of object, carried as bytes under their
  owner's number and version.
- **The reference UI,** `jig-client-view`, is jig's pages, frame, cards, confirmation, drafts and
  notices: state in step code beside the client (`Ui`), and functions from that state and the
  client's documents to skein-ui's semantic tree. Its pages are jig's default arrangement of
  those primitives; an application takes them, rearranges them, or presents jig's objects itself.
- **One object, one card,** wherever it shows, deciding the same thing once; a card says what
  deciding will do from the facts jig's documents carry, and offers only what the document says
  the party may do.
- **Words** come from phrasebooks: the helper `words` for jig's enums, `JigPhrase` for the
  reference UI's sentences, English shipped, overridden phrase by phrase as data.
- **Shells** are the only impure part: skein's text shell with jig's settings, the native shell
  over skein's HTTP client, and jig's browser parts beside skein's.
- **Tested through the surface:** the client's world drives the real client against a scripted
  engine; the joint world runs the same stories against the engine's domain; a referee judges what
  the application was told and what the engine made durable, and, with a tree, what the fake
  person saw.

## Invariants

- No root routes a child of jig's or a request table, reorders what the client gives, decides
  durability, retries or the link, or keeps a map of its own of who asked.
- A child's records precede the transport requests of the same step.
- An owner number is never reused, and every match on an owner is exhaustive.
- Nothing below the presentation knows a page; nothing of jig's knows HTTP but its default mapping.
- The client's domain depends on skein-lib alone; neither it, `jig-client` nor the reference UI
  links smith: turns are decoded below the client's surface.
- The reference UI reads nothing an application cannot, and every node a person acts on or reads
  to decide has a role and a name.
- A deciding act names the revision it saw and goes through the confirmation, whatever the tree.

## Edges

- **Reads:** skein-lib's request table, skein's [UI kit](../../../../skein/docs/design/ui/README.md)
  (tree, diff, phrasebooks, shells, fake person) and the code's
  [rules](../../../../skein/docs/foundation/programming-model.md); the engine's
  [domain](../../domain/README.md) through the [client protocol](../../protocol/client/README.md)
  and its [browser parts](../../protocol/browser/README.md).
- **Read by:** each application's client root, view root and shells (`ops`'s, jig's test
  application's), and their worlds; the tree's [map](../../README.md).

## Decisions

- Presentation is the application's: jig's client knows no page, place or confirmation, so any
  presentation, or none, fits.
- The client is a component, not a child to route: jig's promises (once, durable, kept) live in
  the client and the engine, never in a root's or a page's shape.
- Plumbing and sugar: what must be atomic, only the engine can compute, or its behaviour turns on
  is an operation; a chat, a template, is sugar built from operations by helpers.
- The reference UI is primitives, nothing mandated, and proves the API is enough; a framework's
  closures and signals were turned down for step code under the subset.
- Owners, not connectors, so an application's own child domains fit the same numbering.
- Roots are copied from jig's test application's, not generated; generating them stays open.
- The view's words are their own crate, below the view, built once for every crate above; the
  state as a crate of its own was turned down while its tests share the tree's fixture.
- The client's generic half (keyed requests until durable, level-triggered watches, the link)
  stays jig's while it has one user, and moves to skein when a second wants it.
- jig's check (a decision naming an undelivered revision, a deciding act on a tree that did not
  show its facts) is run in worlds, never mandated at run.

## In the code

- Roots: `jig-client-test-domain` and `jig-client-test-view`, the references written to be
  copied; `ops`'s copies, `jig-ops-client-domain` and `jig-ops-client-view`.
- Reference UI: `jig-client-view` (`Ui`, `jig`, `after_page`, `records`);
  `jig-client-view-words` (`Owner`, `JigPhrase`, `JigRegion`, `JigStyle`);
  `jig-client-view-codec`, its records' generated codec.
- Shells: `jig-client-shell-native`, `jig-client-shell-web`, `jig-client-test-shell-web`.
- Tests: `jig-client-kit` (harness, referee, scripted and joint fronts),
  `jig-client-scripted-engine`, `jig-client-fake-person-browser`; worlds `jig-client-world`,
  `jig-client-protocol-world`, `jig-client-wire-world`, `jig-client-browser-world`.

## Contracts

- [`view-state.md`](view-state.md): the reference UI's stored records, its place and drafts, and
  their keys; the schema is `jig-client-view-codec`'s `schema/records-v1.schema`.

## Open questions

- What was designed and isn't built, and the questions it left: [`unbuilt.md`](unbuilt.md).
