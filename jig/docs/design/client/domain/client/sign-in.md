Contract: how the client signs in and out and handles its credentials and secrets; applications and hosts that sign a client in, keep its credential or show a service's depend on it, and so does the trust between a client and its engine.

# The client: signing in

The types are `With`, `Signing`, `Approval`, `AskedLink` and `Authorized`
in `jig/crates/jig-client-protocol-link/src/boundary.rs`, and
`NotSignedIn` and `LinkView` in `jig/crates/jig-client/src/client.rs`. The
messages they become are the client protocol's
([protocol](../../../protocol/client/README.md)); the map is
[`README.md`](README.md).

## 1. Signing in

- **jig owns credentials, not sign-in flows.** Its own ways of signing in
  are the printed link's one-time secret, a service's credential, and a
  sign-in approved by a signed-in browser (below). Every other way is the
  application's sign-in, on its own routes, ending in a credential it gives
  the client with `Held`, or one its transport carries.
- **`SignIn { with }`:**
  - *`Link { secret, held }`:* the printed link's secret, beside the
    credential the application holds from an earlier sign-in, if any. The
    client sends the component's sign-in with the secret, carrying `held`
    as its credential, and holds the credential the answer gives; an answer
    that gives none keeps `held`, the sign-in the engine kept, unless the
    transport keeps it: a browser's `held` is none, its cookie carried by
    the transport.
  - *`Service(credential)`:* a service's credential, sent the same way and
    answered with a sign-in's credential, held the same way. A credential
    not of a service credential's length is refused at once, unsent.
  - *`Approval { secret, grant }`:* an approval's take, its secret the one
    `Asked` gave (below), and `grant` the grant its loopback return brought,
    or none, sent with no credential. Answered signed in, the client holds
    the credential the answer gives, as a link's. Answered waiting, the
    client sends the same take again by itself after a second,
    `APPROVAL_AGAIN`; answered `not_granted`, a grant that doesn't match, it
    sends the take again after a second without the grant.
  - *`Held(credential)`:* a credential the application obtained by its own
    sign-in, which the client holds as it is, signed in at once.
  - *`Transport`:* the transport carries a credential the client never
    sees, as a browser carries a cookie its server set; signed in at once.
    It is an unlinked client's only sign-in.
- **Sent again while the engine can't answer.** A link's, a service's or an
  approval's sign-in answered not ready, busy or lost is sent again by the
  client, under the same secret, after a backoff drawn from its seed: a
  first span, doubling to a most, each wait within the upper half of its
  span. The client holds that secret in memory while it signs in, never in
  the small store, and drops it at the end. Any other answer ends the
  signing, installing nothing: refused, full, or why a link can't sign in,
  `link_used`, `link_expired` or `link_unknown`, none of which is sent
  again; and an approval answered refused, expired, used or unknown. A next
  `SignIn` or a `SignOut` ends it too. The person's retry after such an end
  is the application's: the same `Link { secret, held }` given again, as a
  native shell does, or the printed link opened again, as a browser does.
- **Why a sign-in installed nothing,** for a link's and an approval's,
  `client.link()`'s `not_signed_in`: not ready; busy, for busy and, for an
  approval's take, for lost, so its application tells a lost take from one
  not yet answered; full, with the deployment's room for sign-ins, the
  earliest saved expiry among them and the link's or the approval's own
  expiry, for the application's words; `link_used`, `link_expired` or
  `link_unknown`, as the answer said; or the approval's take, waiting, not
  granted, refused, expired, used or unknown. Each change of it is told as
  `Link`; the next `SignIn`, and signed in, clear it.
- **Once signed in,** the credential on `Exchange` and `OpenStream` is the
  one held, or none; a `Link` sign-in's is its `held` while it is
  answered. Signed in, every pending read ends, signed out, and the client
  opens the stream, whose hello brings `me`, and opens the watches asked
  before. So a host may sign in after `Start { kept }`, its children
  watching from their start.
- **The sign-in's expiry,** `client.link()`'s `expires`, is the wall time
  the last sign-in's answer gave, for a link's, a service's or an
  approval's. It is none for a credential given `Held`, and none once
  signed out; an application that keeps a sign-in across its own restart
  keeps its expiry beside its credential, as it likes.

## 2. Approvals, asked links and authorizations

Each is one exchange whose one answer the client tells the application and
keeps nothing of.

- **An approval, asked and decided.** One ask and one read or decision may
  be in flight; another for the same place is answered busy, unsent:
  - *`AskApproval { port }`,* sent with no credential, by a client signed
    out, `port` its loopback return, or none: `Asked { secret, code,
    expires }`, the secret the application's to give back in `Approval {
    secret, grant }` and never show, the code to show; or `NotAsked`,
    refused, not ready, busy or lost;
  - *`ReadApproval { code }` and `DecideApproval { code, approve }`,* sent
    with the credential held, or none under `Transport`, by a browser's
    client: `Read { code, state }`, the approval waiting, with when it was
    asked, its kind, its source and the reader's address, an IPv4-mapped
    address read as its IPv4 one; approved, taken, refused, expired or
    unknown; `Decided { code, decided }`, approved, with its loopback
    return's port and grant where the ask named one, the grant a secret the
    application hands to the deciding browser alone and never shows or
    logs, refused, used, expired or unknown; either not a browser, signed
    out, not ready, busy or lost. Answered signed out, the client is signed
    out, as by any exchange (below);
  - *the code* is `ApprovalCode`: eight letters of its alphabet, read from
    what a person types or an address carries, either case, hyphens and
    spaces ignored, and shown as four letters, a hyphen and four.
  - Unlinked, the host carries each as `ApprovalAct` and gives its answer
    back with `ApprovalAnswer`.
- **An asked link:** *`AskLink`,* sent with the credential held, by a
  client signed in, or with none under `Transport`, is answered `Asked {
  secret, expires }`, the secret the application's to give the person's
  browser in the printed link's address and never show or log, `expires`
  the link's wall time; `NotAsked`, refused, not ready, busy or lost; or
  `SignedOut`, the client then signed out, as by any exchange. A client not
  signed in sends it with no credential, and the engine refuses it. At most
  one ask is in flight: another meanwhile is answered `NotAsked` busy,
  unsent. A client with no link answers it at once, `NotAsked` lost.
- **An authorization:** *`Authorize { query }`,* an application's
  authorization request as its query's bytes, sent with the credential
  held, answered `Go { location }`, where to send the person; refused, with
  why; signed out; not ready; busy; or lost. At most one is in flight:
  another meanwhile is answered busy, unsent. A client with no link answers
  it at once, lost.

## 3. The credential and signing out

- **The credential is never in the small store,** nor in the client's
  domain. It is the link's, and `client.link()` gives it: a host that keeps
  a sign-in across its own restart keeps the credential where its platform
  keeps secrets, and gives it back with `Held`.
- **A service's credential, when an owner makes or reissues one,** reaches
  the host once, `ServiceCredential { party, credential }`, before that
  request's answer, which names the service's party alone. The client keeps
  no copy, and the small store holds no answer.
- **Signed out:** an answer, a read's terminal, a watch's end or the stream
  saying so drops the credential held, ends every watch handle (`Ended`,
  signed out), ends every pending read (signed out), parks every request,
  and tells `Link` signed out. The application signs in again as it likes,
  and the parked requests are sent once the same party is confirmed, within
  the engine's retention: keys are the party's across sign-ins.
- **`SignOut`** sends the component's sign-out with the credential held, or
  none under `Transport`, to end the sign-in on the engine. Answered signed
  out, the client drops the credential and is signed out, as above.
- **A sign-out that does not reach the engine** (lost, or answered not
  ready while the engine stops) leaves the party signed in, as they still
  are on the engine: the client keeps the credential and its handles, and
  the link says the sign-out did not reach the engine, `sign_out_lost`.
  `SignOut` again sends it again, which is safe: a sign-out whose sign-in
  has already ended is answered signed out. Signed out meanwhile, whatever
  ended the sign-in, the client is signed out, and the link no longer names
  the sign-out.
- **A sign-out's answer is its sign-in's.** The client knows which of its
  sign-ins each exchange belongs to. Once a newer sign-in is live, an
  earlier one's sign-out answer is dropped, and the newer stands. Nothing
  else the earlier sign-in owes reaches the newer one: an earlier attempt's
  answer is stale to the request table, a cancelled read's late terminal
  fails its token match, and an ended watch's deliveries are dropped by
  their names.
- **A bot relaying a person's decision** holds that person's own
  credential, from the application's sign-in (`Held`), and the decision is
  the person's request, naming the revision the bot showed them: jig adds
  no acting for another.
