# Parties

## Purpose

How people, and the services that act like them, take part: who they
are, what their role lets them do, the requests they make, what waits
for them, their conversations with agents and the tasks they carry out
themselves. It serves every application's clients, through
`jig-client`, and the core, which routes each request through it. The
LLM accounts a person holds are the accounts area's.

## Ideas

- **A party** is a person or a service, known by an identity (a
  provider and a subject) and the credentials jig mints, renews by use
  and revokes ([`identity.md`](identity.md), [`renewal.md`](renewal.md)).
- **Roles are per project,** the core's own: each project's roster, a
  role being an authority and the proposals it may decide, as its
  policy says (owner, maintainer, member, observer by default). An
  adoption may seed roles once from a connector's parties. The
  deployment's roster is project 0's; its owners make projects.
- **Requests** are jig's operations as a party's acts (create, propose,
  message, amend, cancel, release, stop, move, decide, answer, mark
  seen, an owner's acts on the project). Each is keyed by its client,
  checked against the role as an agent's call is against its
  authority, committed and answered once durable; its answer is
  kept under its key for the advertised retention, but `Seen`'s. A
  compound request holds several in one project, all or none. An
  application's own requests share the keys and bounds; their outcome
  is their connector's.
- **The deployment's acts:** where no client is there, a connector
  granted a kind of act asks it in the deployment's name: close a
  person's conversation or standing task, make or amend a standing
  task, add a key, remove an account, adopt, make or delete a project.
- **A project's deletion** closes it in the decision that admits it,
  then ends and erases its tasks, its rows and its adoptions, a row of
  its own kept until whole; its spend alone outlives it.
- **The inbox:** what waits for a party across projects (questions,
  words, proposals, escalations, person tasks, results, a
  conversation's turns), derived from live tasks. Its only own state is
  read positions, moved by `Seen`.
- **A chat** is a template: a client fills it into a `Create` of an
  agent task flagged conversation and kept, and closes it by one
  compound request, its delegates cancelled or moved and the chat
  cancelled with a grace.
- **A card:** a conversation under a charter the application lists
  answers the questions asked of it, and asks its person about one by a
  person task beneath it, linked to the question.
- **Person tasks** have a party or a role as executor: a choice, an
  approval or words. A role's is taken by one holder; a stalled one is
  offered to its next holder.
- **A need's arrival** is told once to the application's root, once
  durable, so it may notify beyond the client.
- **Public reading:** one party fixed in code reads a public project's
  few documents for every visitor ([`public-reading.md`](public-reading.md)).

## Invariants

- Every request is answered once, after its commit; a compound request
  is made whole or not at all.
- No request is acted on beyond the party's role, and none becomes a
  proposal unasked: `Propose` asks, and only where someone may accept.
- No party becomes a root's requester while its escalations have no
  holder.
- A credential is one party's own: no acting for.
- What waits for a role leaves every inbox once one holder acts.
- Nothing read comes back unread, across a restart or a task's end: a
  read position only moves forward, and a task forgotten once read is
  erased with its position in one decision.
- An owner's deletion is refused while the project has a live task;
  only the deployment's act deletes live work. A project being deleted
  takes no new task, and a deletion a restart cut is resumed.
- An act in the deployment's name is made only by a connector granted
  its kind, while a first owner is configured, on its own subject.
- The inbox is bounded: needs are counted and paged from the live
  census; updates are held up to `people.inbox_entries`.

## Edges

- **The core** is its parent: it routes each request to authority and
  the tasks, makes tasks, and tells people what waits for whom; people
  knows tasks by number alone ([engine](../engine/README.md)).
- **Tasks** give conversations, retention classes, person tasks and
  proposals ([tasks](../tasks/README.md)); authority gives policies,
  roles' authority and pools.
- **The clients' component** mints, verifies and erases credentials,
  asks `Whose` and `Renew`, and admits public reads
  ([client protocol](../../protocol/client/README.md)).
- **The views** serve a party's watches of `me` and its inbox.
- **The application's root** gets need arrivals and lists the
  answering charters; its connectors make the deployment's acts, seed
  roles at adoption and answer application requests.

## Decisions

- jig owns credentials, not identity: an application's sign-in ends in
  a `Mint` on its server's word, and jig holds no provider's token.
- Roles are the core's after an adoption's seed: a permission changing
  on a system changes no role, so one authority model holds.
- The inbox is derived from the tasks: nothing to disagree with them.
- Proposing is explicit: no person is asked by accident.
- A chat is a template, not an engine concept: any client may compose
  its close, and the engine never reads a template.
- A person's own answer to their conversations' questions is off by
  default, behind the application's `person_answers`; with it off the
  asked task answers and relays. temper turns it on.
- Sign-ins renew by use with a step of a day, rather than a check on
  every exchange or a ceiling on a sign-in in use.
- An owner ends a project's work before deleting it; the deployment's
  act ends it, for an application resetting what it made.
- Public reads stand behind every signed-in one, and every miss reads
  as unknown, so a visitor learns nothing of what is not public.

## In the code

- `jig-domain-people`: the people child's `Domain`: parties and
  sign-ins, rosters, request keys and kept answers, deletions, the
  inbox's census and read positions; its vocabulary in `boundary`.
- `jig-domain-core`: party requests and the deployment's acts
  (`routing::party`, `admission`), the inbox census, the public index
  and reads (`public`), cards (`Core::run_card`), and
  `answering_charters` and `person_answers` (`configured`).
- `jig-domain-contract`: the operations, `Op` (`ops::acts`), and the
  party vocabulary (`ops::party`).
- `jig-protocol-engine-clients`: sign-ins, `Mint`, the asked link,
  approvals, renewal, services, and public admission and names.
- `jig-client`'s `shapes`: the chat template filled and a chat closed.
- `jig-protocol-store-people`: the people family's codecs.
- Testing: `jig-fake-parties` (scripted parties), `jig-people-kit`
  (their referee).

## Contracts

- [`identity.md`](identity.md): identities, credentials, the ways of
  signing in, services and the deployment's roster.
- [`renewal.md`](renewal.md): a sign-in's life and its renewal.
- [`public-reading.md`](public-reading.md): what a visitor reads of a
  public project, and its admission.
- The people family's stored form:
  [`people-v17.schema`](../../../../crates/jig-protocol-store-people/schema/people-v17.schema),
  the store area's.

## Open questions

- Whether a chat and its transcript are its requester's alone, or what
  an observer reads; a role in the project reads all of it.
- Roles that span projects, as the inbox does.
- Whether the deployment's roster takes a value of its own, rather than
  project 0, so that no check that a project is open can forget it.
- Whether people's request tokens and the core's flights take types of
  their own, so that an untranslated crossing does not compile.
- Whether authority keeps an omitted model of its own, so that its
  mappings to and from people's are each other's inverse.
- Unbuilt work and the questions awaiting the user: [`unbuilt.md`](unbuilt.md).
