# Adoption: forges, repositories and people

## Purpose

How a forge and its repositories come into temper and leave it: a
forge connected or not, set up, ended and removed; a repository located,
adopted into a project with a role, made or copied; what temper may do
there and what its landing branch's rules say; and who each forge
account is. It serves a project's owners in the client and `temper ctl`,
and every part of the connector that names a repository or a person.
The connector's map is [`../README.md`](../README.md).

## Ideas

- **A repository joins a project with a role:** *owned*, where temper
  pushes, opens pulls and lands; a *fork* of an upstream; or *context*,
  read only. A repository temper writes belongs to one project; others
  may adopt it as context, kept for each project, so their lookups, runs
  and follows read it.
- **Named by the forge's id:** the adoption names owner and name, the
  connector locates it, and keeps the forge's id, so a rename or a
  transfer keeps it the same repository. A task names it by a tag
  packing the forge's number and that id.
- **What temper may do is read at adoption:** its user's permission, the
  repository's settings and merge styles, the landing branch's
  protection, and branches already under temper's prefix. Each rule on
  the landing branch is said in words, with what it means for landing;
  temper never changes a repository's rules.
- **People the forge knows:** adoption seeds the human collaborators as
  parties by forge and user, their permission mapped to a role; owner is
  never seeded, and temper's writer and every linked user are skipped.
- **A person's link** says that a forge user is that person, from the
  forge's own word (a box's link) or from evidence the person brings (a
  person's own link); the box's answers first, then a person's, then a
  seed ([`person-links.md`](person-links.md)).
- **Access at adoption:** on a managed or owned Forgejo the setup host,
  holding the admin's token, makes temper's user a collaborator and adds
  its hook before the adoption reads.
- **The picker** lists, per connected forge, what temper can reach: a
  GitHub App's installations, what a Forgejo token can push to, or any
  repository of a managed or owned Forgejo.
- **A repository made or copied:** `MakeRepository` asks an owned or
  managed Forgejo for an empty repository or a copy of a public one,
  which Forgejo fetches itself; its row is kept as it goes, so a restart
  finishes it, and it is adopted once made where `into` names a project.
- **CI workflows** are read from the workflows' directory at the landing
  branch's tip, again only when a landing may have changed it, and kept
  on the repository's record; a refused read keeps what was held.
- **The landing branch** is the adoption's, read wherever temper lands;
  the forge's default branch is only its starting value.
- **Connected or not:** the root knows each forge's connection from the
  routing's events, rebuilt at each start. A forge not connected answers
  every call `NotConnected` at once; a change on it waits without
  spending its stall.
- **Removal:** a deployment's owners remove a forge whole: it ends at
  once, live work is cancelled, secrets and records erased, its box
  group stopped and its directory removed, each act asked again until
  the removal is whole. Nothing on the forge is undone but what temper ran.
- **Kept answers:** the answers to the forge's keyed requests
  (adoptions, openings, makings, follows' acts) share one bounded table;
  a new request first drops expired answers, then the oldest answered.

## Invariants

- The connector never holds a Forgejo admin's token; the setup host does.
- The writer is given when a forge connects and kept as the forge
  client's own record; no effect is made without it.
- No user counts as two people, and temper's writer counts as no one.
- A link is made only from the forge's word or the person's own evidence,
  never from a name or number someone types.
- A box's link is judged again at each start: only the deployment's sole
  owner keeps one, and only under a connector built with `--box`.
- An ended forge stays ended across restarts; its repositories are ended.
- A kept task's names stay until it is erased, and watch nothing.

## Edges

- **Protocol:** forge records, setup plans (`Reconcile`, `Adopt`,
  `Reachable`, `Copy`) run by the routing on the setup host, and the
  store's families ([`../../../protocol/README.md`](../../../protocol/README.md)).
- **skein:** the forge setup plans and the forge's `Protection`,
  `Settings` and `Located` answers.
- **jig:** adoption requests and people acts, provider 0 keys, roles.
- **Clients:** the adoption form, Settings' repositories sheet, the
  welcome's copies, `temper ctl forge link`
  ([`../../../client/forge/README.md`](../../../client/forge/README.md)).
- **The rest of the connector** reads the repository's record (role,
  landing branch, prefix, home, workflows) and the person lookup.

## Decisions

- Kept by the forge's id, not its name: renames and transfers are common.
- Nothing is required of a repository (webhooks, labels, protection, CI);
  polling is the backstop.
- A copy is Forgejo's own migration, so no source bytes pass through the
  engine and no git credential is minted for it.
- The adoption of a made repository is the connector's act, not a
  party's: a long copy can outlive a sign-in.
- A person's own link on Forgejo by OAuth2 with PKCE and a public
  client: temper keeps no forge secret.
- `MakeRepository` refuses a `home` the project already has at
  admission, not after the copy.

## In the code

- `temper-engine-domain-forge`: `adoption` (requests, kept answers),
  `forges`, `connect`, `removal`, `link` and `link_account`, `making`,
  `copy_tree`, `playground`; `domain/connection_wait`.
- `temper-engine-domain-forge-vocabulary`: `making`, `copies`,
  `workflows`, `forge_user`.
- `temper-engine-domain-forge-setup` and `temper-forge-setup`: the setup
  coordinator and the setup checked before any command acts.
- Worlds: the one-process world's `copy` and `ready_copies` suites, and
  the engine domain world's forge routes.

## Contracts

- [`person-links.md`](person-links.md): who a person is on each forge,
  and how a person's own link is proved.

## Open questions

- Unbuilt work and the questions awaiting the user:
  [`unbuilt.md`](unbuilt.md).
