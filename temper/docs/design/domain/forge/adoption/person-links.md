Contract: who a person is on each forge, and so whose review on a forge counts as theirs: a box's link, a person's own link, which answers, and how a person proves an account on a Forgejo is theirs; the forge connector, the engine's root, the clients that link an account, and the owners whose approvals and sign-offs rest on it depend on it.

# A person on their forges

A box's person's link (1), a person's own link (2), which of them answers (3) and how a person makes theirs on a Forgejo (4). Adoption's map is [`README.md`](README.md).

## 1. A box's person on its forges

On a box, the forge knows who its one person is on each forge it can vouch
for, with no collaborator and no adopting again. It keeps that as one fact of the forge's record, its
**box's link** (`../../../protocol/forge/README.md`): on this forge, that party is that user.
One person on a box means at most one box's link per forge, so it has no family, no
bound and no restore of its own, and it goes with the forge if that's removed.
A person's own link (2) is another fact, kept apart; what this section
says of a link is the box's alone.

- **The person is the deployment's sole owner,** handed by the root at each
  start, once the core's and the forge's records are loaded (`../../README.md`):
  the party jig's people answer as the deployment's sole owner (jig's
  `domain/people/README.md`), or none. In that decision every link whose
  person isn't that party is cleared and logged, and while the root has
  handed none, no link is made.
- **Only under a box** (`../../../protocol/setup/README.md`): a forge connector built
  without `--box` makes no link, whatever it's told, and keeps none: in the
  owner's decision above, every link it restored is cleared and logged,
  whoever the owner is, so a box's data started by plain `temper serve` keeps
  no link and its lookups fall back to people's own links and seeds (3). It is the `--box` the connector was built with that decides,
  not the box's pipe: `BoxClosed` (`../README.md`) stops new links for the rest of
  the run but clears none, and the next start judges them again.
- **From an owned Forgejo's `Reconcile`** (`../../../protocol/setup/README.md`): given
  the owned forge's person's login, it answers that account's id or none for
  an account gone. An id links that user to the person; the same link again
  changes nothing; a different id replaces the link, as a person may remake
  their account, and that's logged. An account gone leaves the link as it is,
  and that's logged. A managed or fake Forgejo is given no login, so it never
  links.
- **From a GitHub App's account** (`../../../protocol/setup/README.md`): each `GET
  /app` a plan answers says whether the App is the box's person's, a
  manifest's App whose `AppMade` equals its `AppId` and whose account's
  `type` is `User`. If it is, its account's id links that user to the person,
  as above; if not, the link is cleared and logged. So a restart before the
  link was kept loses nothing, a pasted App replacing a manifest's has no link,
  and an App transferred away and back links again. A read that fails changes
  nothing.
- **Never temper's writer:** a link to the forge's retained writer is refused
  and logged, and the forge keeps what it had. Reviews skip the writer before
  any lookup (`../change/README.md`), so one human counts once on a forge, and temper never.
- **Its log lines** name the forge and what happened: the account gone and the
  link kept, refused as temper's writer, replaced, or cleared.
- **A link replaced** leaves its old user a stranger, or the seed that was made
  for it before the link: a second account of a person who made one on
  purpose, which counts only if a rule asks for two people.

## 2. A person's own link

Outside a box temper knows no person's forge account but by adoption's
seeds (`../README.md`), and a person who signs in, by Google or by a
printed link, is a party no seed is: so an owner who signs in can't
approve. A person's own link says what a box's link says, on this
forge, that party is that user, for any person, under a box or not,
from evidence the forge gives that the person, signed in to temper, is
that user there (4): never a name or a number someone types.

- **Who makes one:** a person, signed in, for themselves alone, on a
  kept Forgejo connected, managed or owned whose record names its
  OAuth2 application (4). A service is refused, as no person; the
  playground's fake forge has no accounts; GitHub isn't offered yet
  (`unbuilt.md`).
- **One each way:** a person holds at most one link per forge, and a
  user is linked to at most one person. A new link of the person
  replaces their old one; a new link of a user another person holds
  ends theirs; each is logged. The latest evidence wins, so a person
  who remakes their account links it again, and one human counts once
  on a forge.
- **Never temper's writer:** a link to the forge's retained writer is
  refused, answered and logged, and every link stays as it was.
- **Kept** in the forge connector's family `PersonLink`
  (`../../../protocol/README.md`), one row per forge and person, written
  in the decision that makes it and erased in the one that ends it,
  restored at start with the forge's records, and erased with its
  forge's removal (`../../../protocol/forge/README.md`). A forge holds at most
  `forge.bindings` people's links, one per person who may sign in
  (`../../../protocol/configuration/README.md`); a new
  person's past it is refused, full. A party removed keeps theirs, as
  a binding stays (`../../../protocol/README.md`). The box's owner
  decision (1) judges the box's link alone: it clears none of these,
  under a box or not.
- **Its log lines** name the forge, the party and the user: linked,
  replaced and the user it had, taken from another party and which,
  refused as temper's writer, or full.
- **A role is the person's own** in each project, read from their own
  key as a box's person's is: a link gives none. An owner gives one
  (`../README.md`).
- **Adoption seeds no linked user** (`../README.md`). A party seeded
  for a user before it was linked stays, role and all, shadowed (3):
  nothing merges.

## 3. Which link answers

On a forge, the lookup by forge and user and its reverse (`../README.md`) read who a user is in this order, and the first that answers wins:

1. **The box's link** (1), for its user and for its person.
2. **A person's own link** (2), unless its user or its person is the
   box's link's: that one is kept, answers nothing on that forge while
   the box's link stands, and answers once it's cleared.
3. **Adoption's seed:** the party whose key names that forge and user,
   unless a link answers for that user.

Going the other way, a party is a user on a forge only where that user
answers back that party: so a party a link shadows is known on no forge
it's shadowed on, and no user counts as two people.

- **A box works as it does:** its link answers first, and its person
  makes no other link a box needs. Outside a box there is no box's link
  (1), so a person's own link answers there.
- **Why the box's first:** a box's link is the forge's own word, judged
  again at each start, while a person's is what they last showed. A
  box's person who links a second account on the same forge would
  otherwise move their approvals to it until the next start moved them
  back; kept, it counts once the box's link is cleared.

## 4. Linking on a Forgejo

The person authorizes temper on the forge, through Forgejo's own OAuth2
provider, and temper reads which user did from the ID token the forge
signs; then the person, signed in to temper, takes that evidence for
themselves with a code only that browser showed.

- **The forge's application:** a deployment's owner makes one OAuth2
  application on the Forgejo, a public client (Forgejo's "Confidential
  client" off), its one redirect address `PUBLIC/forges/N/link`, PUBLIC
  the deployment's public address (`../../../protocol/README.md`)
  and N the forge's number, and gives temper its client ID, which the
  forge's record keeps (`LinkClient`, `../../../client/README.md`), none
  clearing it. temper keeps no secret: a public client rests on PKCE,
  S256, and its exact redirect, as the box's Forgejo does with temper's
  own provider (`../../../protocol/README.md`).
- **The start:** the person's `LinkAccount { forge }`, with no code.
  The forge refuses a service, as no person; a forge unknown, ended,
  fake or not a Forgejo, as not offered; one whose record names no
  client ID, or whose place names no web address, saying so. Otherwise
  temper holds a fresh state, a PKCE verifier and a nonce with the
  person and the forge, and answers the address to open: the forge's
  web address, `/login/oauth/authorize`, with the client ID, the
  redirect address, `response_type=code`, `scope=openid profile`, the
  state, the S256 challenge and the nonce.
- **On the forge:** the person, signed in there, authorizes temper,
  which Forgejo asks once per application, and the forge sends their
  browser to the redirect address with `code` and `state`, or with an
  `error`.
- **The return,** `GET /forges/N/link`, a route of temper's on the
  clients' listener (`../../../client/forge/README.md`): the state's
  start, matched in constant time, held for that forge and alive.
  temper sends the code to the forge's API place,
  `/login/oauth/access_token`, with the client ID, the redirect address
  and the verifier, and takes the ID token the forge answers. It counts
  only if it is signed RS256 by a key of the forge's key set,
  `/login/oauth/keys`; its issuer is the one the forge's discovery
  document, `/.well-known/openid-configuration`, names; its audience is
  the client ID; its nonce is the start's; and it is unexpired. All
  three are read at the API place, as every read of the forge is, never
  at the web address the browser used. Its `sub`, a decimal number, is
  the user; its `preferred_username`, the login, is for words alone.
  temper keeps no token the forge answered. The start is spent; the
  person, the forge, the user and the login are held under a fresh
  finishing code, and the page shows it.
- **The finishing code:** the person's `LinkAccount { forge, code }`,
  from any client signed in as them. Only the person who started may
  take the evidence: a code made for anyone else, unknown, spent or
  past its life is answered unknown, and nothing changes. So an address
  someone else started, opened in another person's browser, links no
  one: its code shows only where it was authorized, and only its
  starter can use it. Taken, the link is made (2), and the answer names
  the login, the user and what it replaced or took.
- **Held in memory alone:** starts and codes, one use each, at most
  `setup.states` of each at once, a start past it answered busy, each
  alive at most `setup.state_life_ms` (`../../../protocol/configuration/README.md`).
  A restart forgets them, and the person starts again.
- **The return's pages,** temper's, with no client: each says nothing
  was linked yet, and names HOST, the forge's web host.

| What the return found | The page |
|---|---|
| the evidence held | "One step left": "HOST says you're **LOGIN**. To link that account to you in temper, give temper this code within MINUTES minutes, from a client signed in as you: `forge link N CODE` with `temper ctl`." and "It works for whoever started this link alone." |
| the forge's `error` | "HOST didn't authorize temper": its `error`, and "Nothing was linked. Start again with `forge link N`." |
| a state unknown, spent or past its life | "This link can't continue": "It was used already, it's too old, or temper didn't start it. Start again with `forge link N`." |
| the exchange or the token refused | "temper couldn't read who you are on HOST": what failed, never a token, and "Nothing was linked. Start again with `forge link N`." |
