# jig's client: unbuilt

What the design of jig's client asked for and the code hasn't built: its README, root.md (the application's client root), pages.md, objects.md, view.md, view-crates.md, testing.md, the loose client-stack.md, and their status files. One line each; the map is [`README.md`](README.md).

## The client root and its modes

- A service's client root: a root holding the client in its service mode, with the service's logic as its children, no presentation, `SignIn` with a service's credential at start and its small store a file; no host or world runs one, though the client takes `With::Service` (root.md and its status; client-stack.md and its status).
- The one-shot mode: a client that signs in, reads or sends, waits for the durable answer and exits, its small store in a file; no host or world runs one (client-stack.md and its status).
- An application's own child domain's client side: an owner that is no connector, numbered in the same enum, whose families' requests, reads and subjects the engine's root routes to that child domain; no build has one (root.md and its status).
- Question: how the engine's root routes an application's requests, reads and subjects to a child domain that is not a connector, and how the people child admits them (root.md).
- Question: whether each client root splits by mode, so that a host that only runs a linked root is never handed the unlinked variant it still matches as a cell it never reaches (root.md).
- Question: whether the client root's routing and wrapping, which have one shape, are generated from a short description rather than copied from the reference root (root.md).
- Several applications in one client: one person's inbox across applications that share their people, as several applications' clients side by side in one host, each with its own client root, client, link and owners and no root above them (the client's README).

## The reference UI's pages and cards

- The project's policy section shows the project's overrides of the application's templates (pages.md and its status).
- The deployment page shows each connector's request budget (pages.md and its status).
- The owed cards as a primitive of their own, `pages::owed`, so that an application can place them apart from `after_page`, which builds them inline today (pages.md, view.md and their status files).
- Cards for the objects a turn's calls made (the tasks a delegation made as chips, a proposal as its card): the view shows a call's objects as cards, but turns decode with no objects (objects.md, view.md and their status files).
- The helper `words` holds phrases for executors and outcomes, beside phases, holds and refusals (view.md and its status).
- Digests: what happened while the party was away, beyond updates (pages.md).
- A plan shown as a graph, rather than "after" on each line (pages.md).
- Comparing attempts of one task side by side (pages.md).
- A board across projects, for a party with several (pages.md).
- A conversations row of a held task that awaits nothing else says it with the helper's held word, once the row reads its chip (view.md).
- Words beyond text: files and images, in a person's words and in a result (objects.md).
- A run's brief, kept, so that a person reads why an agent did what it did (objects.md).
- A procedure's steps, kept, as its log on its page (objects.md).
- Question: who may see what among a project's parties as the client shows it: whether a member reads another's chats and transcripts, and what an observer sees (the client's README; pages.md).
- Question: whether a chat proposes its own name; its person names it today, and the name is its title (pages.md).
- Question: which page of the reference UI shows a person's own LLM accounts, from the accounts watch, and its place among the reference UI's places; until settled an application shows them on its own page (pages.md).
- Question: whether a chat started from a task holds a reference to it, to message it (objects.md).
- Question: bundling an application's parts into the answer of the jig read that names them, to save a round trip (the client's README).
- Question: search across the work (the client's README).
- Question: notifications beyond the client, as an application's connectors (the client's README).

## The view and its drawings

- Drawings: the view root's `draw` routing each drawing by its kind's owner, jig's own `draw` (returning false), the test family's drawing code, its golden scenes and its act on a drawing; no view root routes `draw` today (view.md, testing.md and their status files).
- jig's own drawing kinds, such as a chart every application shares, drawn by jig's `draw`, once a second application draws the same kind (view.md).
- The view's cleanup: `jig-client-view` drops its unused `_limits`, `_env` and `_out` parameters and widens lengths with skein-lib's `len_u64` instead of `u64::try_from` at its remaining sites, once its UI work releases the crate (view.md and its status; jig's debts D041 and D043).
- The view's state as a crate of its own, between the words and the tree, once its tests have a harness the tree's tests needn't share or the view nears the size bound again (view-crates.md).
- Question: what right-to-left languages ask of jig's phrasebooks and pages beyond skein-ui's right-to-left text (view.md).
- Question: whether jig's limits count each page's own text rather than every node of every page at its most, so that an application's longer texts fit skein-ui's text bound in a small terminal (view.md).
- Question: whether a long authority, shown in part, opens a window a person reads further (view.md).

## Testing

- The scripted engine shares the core's query admission, subtree counts and folds; it keeps its own, which differ from the core's where no shared story reaches (queries the view cannot send, a person task's count, a fold's held-below), with no reason recorded (testing.md's status).
- The scripted engine matches a role recipient against every role form, as the core does; it matches only a policy's held role, so it holds a member's delegate on the person where the core holds it on the policy's escalation role (testing.md's status).
- On the protocol front every party signs in by the printed link over HTTP; a party other than the first signs in by the people domain's `Mint`, and only its later calls cross HTTP (testing.md's status).
- Question: whether every conformance scenario also runs with people in front in the joint world, or only the stories about people (testing.md).
- Question: how the client roots' arms are covered, as for the engine's root (testing.md).
- Question: whether a story that needs a document the shared stories cannot seed is worth seeding so the joint world checks it; default, it stays on the scripted front alone (testing.md).
- Question: whether the link's tests read the scripted engine's wire projections rather than keeping their own encoders, at the cost of a dev-dependency cycle; default, they stay (testing.md).
