# temper's client: the forge

## Purpose

The forge connector's side of temper's client: a change's way to
landing and its holds in the forge's words, a project's queues,
approvals waiting on a review, adopting repositories, the deployment's
forges, the playground, a chat's files, task rows' parts and what a
visitor reads. It serves temper's pages in every shell, and `temper ctl`
and the agents' tools, which run the same forge side.

## Ideas

- **The forge's side** is the client root's child for the forge
  connector, its asker the owner `Forge` (FORGE, 1). temper's pages (2)
  and the agents' tools' runner (3) are the other owners and ask only
  for jig's operations. It reads and watches the FORGE family's reads and
  subjects, each naming its scope (a project, the deployment or the
  party's own), holds the adoption sheet, sends the forges' requests, and
  reads, starts and resets the playground.
- **Words without a document:** the connector, a resource by its path
  (OWNER/NAME on HOST, a branch, a pull request, an issue) and a kind are
  said from their numbers alone. A part the forge's side doesn't read
  says "Shown on the forge.", never loading, never an error.
- **A change's panel** is watched while its task's page is open: its step
  on the way to landing, with side steps (repairing, updating, resolving,
  recreating, reopening) and after landing (verifying, red, cleared), its
  reason in words, its gates, approvals, CI, counts used and allowed, and
  its hold in the forge's words with what a release does. Code stays on
  the forge: the client links to it, and shows states and verdicts.
- **Queues are shown, not managed:** the subject `changes` gives each
  branch's queue or train in order, what landed and a branch's red, for
  the `Changes` page; order moves through goals' priorities alone.
- **Needs you's forge cards:** the subject `approvals`, of the party's
  own scope, gives a card for each change waiting on the person's review
  on the forge (the rule, the path sets it signs off, who can still sign,
  its size, a link to review on the forge), a follow's owner's cards, and
  the projects running by temper's stock. The subject `status` says what
  changed in a project since the person last looked.
- **Forges are records, not configuration:** each is made by the set up
  or connect that brings it, at runtime. The `Forges` page, for a role
  holding the deployment's connectors, lists them with their connection,
  offers Replace for what was pasted, and removes one, confirmed. The ways
  in: Forgejo on this machine; GitHub through an App made from temper's
  manifest, or one's own with its key pasted; a Forgejo elsewhere, as its
  admin or with its bot's tokens.
- **A connect's browser steps run in a new tab,** on temper's routes
  ([`served.md`](served.md)). The page that sent it waits and learns how
  it ended from the `forges` watch alone; the terminal prints the link
  and never opens it.
- **Adoption** is the sheet "Add repositories" (`Adopt { project }`): a
  connected forge's repositories temper can reach, a page at a time
  (`Reachable`), searched and picked, the project's own marked;
  "Not listed" for one named by owner and name, with what would make it
  reachable; or a repository made there, empty or a copy. Each outcome and
  refusal is said with its remedy.
- **The playground** is ordinary records the engine makes on a start and
  erases on a reset; the forge's side reads `playground` again whenever
  its link goes live, its own start or reset is answered, or the `forges`
  watch changes the fake forge's row.
- **A chat's files** (`forge::files`): sending a person's files to a chat
  and reading back a file it handed, in pieces of 65,536 bytes, the
  engine's name rule checked before anything is sent. Written once; when
  a request goes and what is said stay with each client.
- **Task rows' parts,** owner FORGE at the client wire's version: a
  goal's, a chat's, a milestone's, a change's, a piece of work's and an
  inbox need's, each saying what needs attention in its piece of work.
- **Public documents:** a visitor's change, landings and landing are
  projections of their own, holding no string ([`public.md`](public.md)).

## Invariants

- The forge's side is step code: no io, no configuration; its retained
  state is bounded by its limits.
- At most one adoption is pending, kept by `jig-client` until answered,
  and one `Reachable` page; the picks are bounded.
- A pasted key or token is a secret field, never kept: emptied once sent
  and answered, or once its connect stops.
- How a connect ends is read from the `forges` watch, never assumed from
  its answer.
- The forges' reads and requests are the deployment's connectors' role's
  alone.
- The engine serves one client wire version: a client of another build
  is out of date for the forge, and its kept adoption is dropped.
- A row whose part isn't made keeps the part decoded before.
- Links to the forge are external: shown, never opened by the client.

## Edges

- **jig:** `jig-client`'s families, watches, kept requests and parts, and
  the slots jig's pages leave a connector.
- **The engine:** the FORGE family over `temper-client-protocol-wire`;
  its meaning is the client's server contract ([the client's
  map](../README.md)). What the parts show is the forge connector's
  ([`../../domain/forge/README.md`](../../domain/forge/README.md)); the
  connects are the setup's host's
  ([`../../protocol/forge/README.md`](../../protocol/forge/README.md)).
- **Readers:** temper's pages ([`../pages/README.md`](../pages/README.md)),
  `temper ctl` ([`../ctl/README.md`](../ctl/README.md)), the gallery.

## Decisions

- Forges kept by the store and made from the client, not named in
  configuration: a forge is connected without a restart.
- A connect in a new tab, its page waiting on the `forges` watch: every
  end is said on the forge's row, and no tab is sent back.
- The picker's page is a keyed request, a fresh read of the forge each
  time, not a read: no pages are kept, so a row may move between pages.
- `Reachable` names no project: the client marks the project's own
  repositories rather than the wire filtering them.
- The family's records are generated from one schema and served at one
  version, so the schema is their form and no document restates it.
- Public records in a schema of their own, never a cut of a panel: a
  field reaches a visitor only on purpose.
- The files protocol in one module both clients run.
- The Repositories tab draws a repository's name and forge alone (the
  user, 2026-11-05), not its role, health or landing rules.

## In the code

- `temper-client-domain-forge`: `forge::Side` and its modules: `family`,
  `sheet` and `form` (adoption), `forges`, `connect`, `admin`, `github`,
  `tokens`, `replace` and `listed` (the Forges page), `panel`, `changes`,
  `approvals`, `status`, `playground`, `files`, `words`; and `parts`,
  `public`, `owner`.
- `temper-client-tools-forge`: ctl's forge, forges, adopt, making and
  checkpoint tools.
- Views: `temper-client-view-parts`' `forge` (Forges, connect, the
  sheet), `temper-client-view-work`'s change, changes and approval cards.
- Server: `temper-engine-service-component`'s `setup::routes`;
  `temper-engine-domain-forge`'s `views` and `public` projections.
- Worlds: `temper/tests/client`, the client joined to the engine's root.

## Contracts

- [`served.md`](served.md): the browser's routes on the clients'
  listener during a connect, an install or a person's link.
- [`public.md`](public.md): what a visitor reads, and what never crosses.
- The family's records:
  [`client-wire-v1.schema`](../../../../crates/temper-client-protocol-wire/schema/client-wire-v1.schema)
  and
  [`public-v1.schema`](../../../../crates/temper-client-protocol-wire/schema/public-v1.schema).

## Open questions

- A visitor's links to the forge where a repository is known public.
- Unbuilt work and the questions awaiting the user:
  [`unbuilt.md`](unbuilt.md).
