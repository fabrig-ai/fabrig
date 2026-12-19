Contract: who a party is, how it signs in and who may act as whom; the clients' component, an application's sign-in and its `Mint`, and its connectors depend on it.

# Parties and identity

A party is a person or a service. This is how jig knows one: its
identity, the credentials jig mints for it, the ways of signing in, and
the deployment's own roster. How long a sign-in lives is
[`renewal.md`](renewal.md). The people family's stored records are
[`people-v17.schema`](../../../../crates/jig-protocol-store-people/schema/people-v17.schema).

- **An identity is an identity provider and a subject.** An identity
  provider, a *provider* here and in the configuration's `providers`,
  is one of the application's ways of signing in, numbered in its
  configuration: an OAuth server, a company's directory, a chat
  platform's identity, or the deployment itself, for services'
  credentials. The subject is the provider's stable id for the party; a
  login and a name come with it, for display only.
- **An LLM provider is no identity provider.** OpenAI, Anthropic or a
  local model's server is configured and numbered apart, and signs
  nobody in to jig. An LLM account's subject is the LLM provider's for
  the account, never a party's identity: signing an LLM account in
  changes no one's identity, and one person may hold several.
- **jig owns credentials.** It mints a credential for an identity,
  verifies each one presented to its party's sign-in, expires it a
  configured time past its last use ([`renewal.md`](renewal.md)), and
  revokes it when its party signs out, or when an owner reissues a
  service's (below). A sign-in is committed by the core, which gives it
  its number; the credential's digest is kept by the clients' component
  in the store's secrets, so a restart signs nobody out. The domain
  names a sign-in only by its number, and says each that ends or
  expires, so the component erases its digest. A sign-in expires when
  either its monotonic deadline, from its making or last renewal, or
  its saved wall expiry is reached. Both clocks make its people timer
  due; a backward wall correction never extends the monotonic deadline.
  Making, renewal and restoration arm both; timer scheduling translates
  the saved wall expiry at the current supplied clocks.
- **Four ways of signing in are jig's own:**
  - *the printed link,* on one person's machine: the clients' component
    draws a one-time secret at start, which the application's startup
    prints in a URL of its own; presenting it signs in the configured
    first owner it names, and spends it. An application enables it by
    configuration, on loopback only;
  - *a service's credential* (below), presented to sign in as that
    service;
  - *a sign-in approved by a browser:* the clients' component holds an
    approval a client asked for until a browser signed in by its cookie
    approves it, and at its take asks people `Whose` the approving
    sign-in is (below) and signs that identity in afresh, as the printed
    link does, held none. People sees an ordinary sign-in of the
    approver's person, counted, full and expiring as any; an approver
    whose sign-in has ended is no signer, and the take signs no one in.
    Nothing of the approval reaches people before the take;
  - *an asked link:* the clients' component draws it for a person's
    sign-in that asks, and at its sign-in asks people `Whose` the asking
    sign-in is and signs that identity in afresh, held none, with the
    asking sign-in's saved expiry as its cap. The core hands the cap to
    people with the sign-in, `until`: the sign-in made expires at the
    earlier of its life and the cap, by both clocks, as any sign-in's
    saved expiry arms them; a cap not after people's wall time signs no
    one in, answered refused. Every other sign-in has no cap, and a held
    sign-in kept keeps its own expiry.
- **A sign-in held is kept.** A person signing in by the printed link
  while presenting the credential of a sign-in of their own keeps that
  sign-in, rather than making another beside it:
  - *the clients' component authenticates it* as it does any exchange's
    credential, its digest under its number and its saved expiry, and
    names that sign-in to the core as *held*; one unknown, ended or
    expired is held by no one, and signs nobody out;
  - *people decides whether it is the same person's:* a held sign-in
    whose person is the one the identity signs in, live by both its
    clocks, is the sign-in's answer, with its own number and its saved
    expiry, and nothing is written. Anything else (no sign-in held,
    another person's, one past either clock) signs in afresh, as
    without one;
  - *it extends nothing:* the kept sign-in's expiry stays as it was
    saved, and its credential is the one the person holds, so none is
    drawn, kept or handed out;
  - *before capacity:* the held sign-in is checked before the
    deployment's sign-ins are counted, so signing in again by a fresh
    link never fills them;
  - *the numbers drawn go unused:* the candidate person and the sign-in
    number the core drew for the exchange are kept by no one, and the
    core's next commit saves its counters past them, as after a sign-in
    refused as busy. A gap in the numbers is harmless: they name, and
    are never reused or counted; capacity counts the sign-ins held;
  - *checked once, by people:* a held sign-in that ends or expires
    after the clients' component checked it, before people answers, is
    no longer live there, and the person signs in afresh.

  Only the printed link offers a held sign-in: a `Mint`, a service's
  sign-in, an approval's take and an asked link sign in afresh.
- **Full sign-ins say so.** The deployment holds at most
  `limits.people.sign_ins` sign-ins. A sign-in that would make one more
  is answered *full*, apart from busy:
  - *what it carries:* that limit and the earliest saved expiry among
    the sign-ins held now, which one still in use renews past, so it
    promises no room. No person, number or count: the printed link's
    holder, the deployment's first owner on its own machine, and an
    approval's taker learn the earliest a sign-in now expires, and
    nothing of whose; a `Mint` and a service learn only busy;
  - *after the held sign-in:* a person keeping their own sign-in (above)
    is never answered full;
  - *only while every sign-in is live:* the deployment's sign-ins are
    counted as held, and one past either clock is held until its timer
    ends it. A sign-in that finds them full while one of them is past
    either clock ends that one there, the one its timer would end next,
    as the timer would (its digest erased, its end said), and takes its
    room: ending what has expired is no eviction. So full is answered
    only while every sign-in is live by both clocks, and its earliest
    expiry is always to come;
  - *it waits for an end:* no wait of seconds frees it, only a sign-in
    that ends: its person's sign-out, its expiry, or an owner's reissue
    of a service's credential. Nothing ends, shortens or grows to make
    room;
  - *nothing is written,* and the numbers drawn go unused, as for busy.
    Full is an answer, never saved, as busy and not ready are not.

  *Busy* stays for what passes or is the deployment's own: a new identity
  while the people table is full, and a bootstrap sign-in that would
  seed a holding past a roster's `people.holdings`. Neither meets the
  printed link past bootstrap: its first owner is not new.
- **Every other way is the application's sign-in.** It runs on the
  application's own routes, redirects included, and verifies who the
  party is. Its server then gives the clients' component a `Mint` naming
  that identity: the provider's number, the subject, a login and a name.
  The core commits a sign-in for it, and the component answers with its
  credential, which the application carries as it chooses (a cookie, a
  bearer). jig takes the server's word for the identity, so a `Mint`
  comes from the application's server code, never from a client. It
  names a provider the configuration gives as the application's; one
  naming any other, the printed link's or the deployment's, is refused.
- **The domain sees an authenticated identity,** and the kind of party it
  is, never how it was verified. jig is given no identity provider's
  token: what the application's sign-in received is the application's,
  and jig acts on no system as a party. An LLM provider's record is an
  LLM account's, kept by the protocol layer and lent only to pay for
  runs.
- **Whose sign-in, for the OpenID provider.** The clients' component,
  as the deployment's OpenID provider, names a signed-in person to the
  deployment's other applications by their identity. It asks people
  whose a sign-in is: `Whose`, with the sign-in's number, answered with
  the signer, its party's identity and kind, or with none for a sign-in
  unknown, ended or past either clock. It is a read: nothing is written,
  and no limit is spent.
- **No acting for.** A credential is one party's own. A bot relaying a
  person's decision holds that person's credential, obtained through the
  application's sign-in, and the decision is the person's request,
  naming the revision the bot showed them.
- **A party record** is made the first time an identity signs in, and
  kept.
- **Services** are parties whose provider is the deployment: an owner
  makes one in a project, with a role, and jig mints its credential. A
  service makes the requests a person makes, and its inbox is read by
  its program, not shown.
  - *Its identity* is the deployment and the service's number, recorded
    when the service is made, so its sign-ins find it; a sign-in of the
    deployment's naming no service makes no party.
  - *An owner reissues its credential:* `ReissueService { party }`. A
    new one replaces it, and the sign-ins made with the old end. This is
    how an owner who lost the credential, or fears it leaked, gets one
    again; the party, its role and its history stay.
  - *Who may reissue:* an owner in the deployment, or an owner of every
    project whose roster holds the service, which must hold it in one at
    least. A service is made in one project, but another's owner may
    give it a role there; owning that project alone would hand over the
    service's roles in the first, so it does not suffice. Never the
    service itself, and never in a compound request.
  - *Checked in order,* each refusal with its reason: no party of that
    number, `Unknown`; a person, or the asking party itself, whose own
    sign-in the act would end before its answer, `NotOffered`; an asker
    who may not, `Role`, carrying their role in the deployment.
  - *In the decision that admits it,* every live sign-in of the service
    ends as its expiry ends it: its row erased, its end said, so the
    clients' component erases its digest and ends its streams, the
    watches it opened ending signed out. Nothing else is written: the
    party, its identity and name, its holdings in every roster, its
    pool, its tasks, its inbox and read positions stay.
  - *It keeps no answer:* sent again under its key, as a client sends a
    request whose answer it lost, it reissues again, ending any sign-in
    made since and drawing another credential, so the credential
    answered last is the live one. The clients' component draws it once
    people has answered, keeps its digest in place of the old one's and
    answers it once.
- **The first owners** of a deployment are named in its configuration;
  everyone else gets a role from a project's owner, or by adoption's
  seed. The first owners decide the deployment's LLM accounts.
- **The deployment's roles** are a roster of their own, kept as
  project 0's: a party's role in the deployment, on which the
  deployment's scope is admitted.
  - *The first start* makes each first owner its owner, whether or not
    configuration seeds a project. It is seeded then only: a later start
    reads it from the store, and seeds it into no store that lacks it.
  - *Project 0 is no project.* Configuration names none, and a party's
    projects, in their frame, in `me` and in an account's readiness,
    leave it out: it is read only as the party's role in the
    deployment, `me`'s `deployment_role`.
  - *Its roster counts* against people's `projects`, as a project's
    does, and never against authority's: it has no policy.
  - *Its owners make projects,* and hold no role in a project by it: a
    project's roles are its own roster's, which a first start fills
    with the first owners because configuration names them.
- **`public` is no project's role.** It is the public party's, fixed in
  code, with no number, so no policy can name it
  ([`public-reading.md`](public-reading.md)).
