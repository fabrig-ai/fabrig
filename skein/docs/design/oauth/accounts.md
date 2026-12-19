Contract: how skein's accounts driver, `skein-oauth-accounts`, keeps, lends, refreshes and forgets OAuth records, the stored form of the records it keeps, and which redirects it takes; every owner that signs people in through it (jig's accounts and sign-ins among them), the records already kept in owners' stores and private files, and the people whose browsers reach its listener depend on it.

# The accounts driver

`skein-oauth-accounts` runs sign-in, refresh, keeping and sign-out end to
end for the protocol layer that owns it, and lends access tokens: a local
host's accounts with an LLM provider, or a service's sign-in of people
through an issuer. It drives the client of [client.md](client.md), one
`Client` per exchange, and knows no service's domain, account names or
policy. Its owner seeds its cryptographic generator, from which each
sign-in's state, verifier and nonce are drawn.

## Accounts

An account is configuration, named by a number. Those given when the
component is made are named by their index, 0 to n − 1, and the owner adds
others while it runs, each under a number of its choosing that no live
account holds. A name is stable for the account's life: the component
never renames or reuses one on its own. An account has:

- **its registration** ([client.md](client.md)), and the token endpoint's
  address, resolved before the loop, with its transport: TLS, with the
  roots it trusts, or plaintext on loopback. Where the registration's terms
  name endpoints on other origins (the metadata, the key set, revocation),
  the account has each origin's address and transport too. A key set's URL
  found in the metadata on an origin the account was not given is refused,
  and the sign-in fails as unverified: the component resolves no name while
  it runs. A public client's redirect is a loopback one, or the account is
  refused;
- **its source:** sign-in, whose records come from the issuer through this
  component; or handed in, whose access-only records the owner supplies;
- **its keeper** (Keeping records), and whether its record is shared with
  other processes.

## Lending and refreshing

- **One exchange per account at a time.** A grant asked for while the
  account's refresh runs is answered by that refresh.
- **Kept before lent.** A new record is kept before its token is
  granted. An owner's `kept` that arrives after an abort, or for a keep
  no longer pending, is stale and dropped. One that cannot be kept is not
  lent, and the previous generation stays usable while it is valid.
- **Refreshed while held.** While a grant is held, the component refreshes
  the account's record its refresh lead before expiry and tells the owner
  the new generation, `granted` again. A grant asked for when the token
  expires within the lead refreshes first. An account whose grant nobody
  holds is not refreshed, unless it is wanted. A `rejected` token refreshes
  once; a second rejection of the same generation fails the grant. No
  refresh is asked before the record's earliest refresh time; a grant asked
  for meanwhile is answered with the token held while it is valid.
- **Never back to back.** A record the component has just kept from its own
  sign-in or refresh is not refreshed by its lead before half its remaining
  lifetime has passed: its next refresh is at the later of its lead before
  expiry and that half. A refresh lead longer than a token's lifetime thus
  refreshes a held grant at once, then at each half-life, never in a loop.
  A record loaded or read, not kept by this exchange, keeps its lead as it
  is, so that a raised lead refreshes it at once.
- **A wanted account** is refreshed at its refresh lead before expiry
  whether or not a grant is held, so that an idle account keeps its refresh
  token alive and a run finds a fresh token. With no grant held, the new
  record is kept and nothing is lent; a refresh that fails tells the owner
  `failed`, so that it learns the account needs a sign-in without waiting
  for a run. A wanted account that holds no record, or an access-only one,
  is not refreshed.
- **Granted scopes.** The required scopes a sign-in was not granted are
  named in `signed in`; its record is kept and the sign-in has succeeded. A
  grant of a record that lacks a required scope fails as not granted, and
  nothing is lent, until the person signs in again with them.
- **Another subject.** A sign-in that names the subject it expects, and
  returns a record of another, keeps nothing and fails as another subject:
  signing in again never puts another person's record under an account's
  name.
- **Accounts come and go.** `add` admits an account under a name no live
  account holds, within the accounts limit, or is refused (the name taken,
  or full); an account kept in private files starts loading its record.
  `remove` refuses the account's new requests; a sign-in waiting for a
  person, a grant held or asked, and a refresh not yet sent end as
  cancelled; an exchange already sent, and its keep, finish first, so that
  a rotated refresh token is never lost; then its listener and sockets
  settle, and `removed` follows. The name is then free for `add`. Removing
  an account forgets nothing it kept: its record stays with its keeper.
- **Sign-out** is an exchange, for a signed-in account that holds a
  record. It revokes the record's refresh token where the registration has
  a revocation endpoint, then forgets the record: an account kept in
  private files removes its file, and for one the owner keeps, `signed out`
  tells the owner to drop its own. A held grant ends as expired. `signed
  out` says whether revocation was confirmed: an unconfirmed one, or a
  registration without revocation, leaves the issuer holding a grant that
  the owner tells a person to disconnect at the provider. A file that
  cannot be removed fails the sign-out as not kept, after revocation; the
  account holds no record either way, and a record it loads again later has
  a revoked refresh token, which its first refresh finds. A handed-in
  account is refused (its source is the owner's), and so is an account with
  no record.
- **Access-only records are lent, never refreshed.** A grant of one is
  answered while it is valid. At its lead before expiry the owner hears
  `expiring`, once, so that it can ask a person to renew the token at its
  source (a sign-in's, by signing in again); past expiry, or once its token
  is rejected, a grant fails as expired, until a newer record comes: handed
  in by the owner, or from a sign-in. A hand-in of a record with a refresh
  token is refused. The component never writes to the record's source.
- **Close and abort.** On the owner's close, an exchange in flight with the
  issuer finishes and its record is kept; no refresh starts after it. An
  abort ends every exchange as cancelled and aborts every socket: a rotated
  refresh token whose answer an abort cuts off may be lost, as after a
  crash.

## Keeping records

- **The keeper is the owner's choice, per account:**
  - skein's private files: one file per account, replaced whole and durable
    before a grant, and loaded at the start;
  - or the owner's own store, as a service keeps its secrets among its own
    records: the owner hands in the kept record when it makes the
    component, and each new one goes out as `keep`, lent only once the
    owner answers that it is kept.
- **A handed-in record is not kept:** its source is the owner's, which
  hands in a fresh one.
- **Nothing else is kept:** a sign-in's state, nonce, code and verifier,
  the issuer's keys, and the client secret, live only in the exchange.
- **The record's form is a schema's.** A kept record is the versioned
  record `SavedToken` of skein-oauth's family, `skein-oauth`, in
  `schema/oauth-v3.schema` of its codec crate, `skein-oauth-codec`
  (`skein/crates/skein-oauth-codec/schema/oauth-v3.schema`), beside the
  code generated from it, at version 3: the version first, then the key,
  the generation, the expiry, the access token, the refresh token and the
  metadata, each `option` where it may be absent, and the fields version 3
  added. A record of another form is unreadable, and its account signs in
  again, as after any change of a record's form (below). Its ceilings are
  generous and fixed: each token and the metadata 65,536 bytes, the issued
  client id, the scopes and the subject 4,096, the times nanoseconds of
  wall time. The owner's `Limits` stay its runtime limits, under those
  ceilings, refused past one where the owner makes them, and
  `record_bytes` still bounds the whole: every bound is the runtime
  limits', never the schema's ceilings. The saved token is a format
  outside the store's registry, fixed at version 3: a change designs and
  brings how the deployed store gets there. An owner hands the component
  records of the current version only; where it holds one inside a
  registered record, its field is a `secret N holds skein-oauth
  SavedToken`, so layout conversion includes the held record. The owner
  still decodes and checks it with `decode_record`. A record kept in
  private files is read by the current version alone.

**Loading a private record.** At the start, an account kept in private
files opens its private directory, making it if absent, then loads its
file. A grant or a sign-in that arrives meanwhile waits for the load, which
ends in one of three ways:

- **A record:** the account holds it, as if the owner had handed it in
  as kept.
- **No file:** the account holds no record. A grant fails as expired,
  as for an owner's store with nothing kept. A sign-in goes ahead, and
  stores its record expecting the name absent.
- **Unloaded,** with where (the directory or the file) and why:
  - **Unreadable:** the file loaded but holds no record this version
    reads, either damaged or of another version, or, under a registration
    whose client id is issued, without one. A grant fails as unloaded. A
    sign-in goes ahead and replaces the file, stating the digest of the
    bytes it loaded. This is how a person signs in again after a record's
    format changes.
  - **Refused:** io refused the directory or the file unread, naming
    what it found (a link, the wrong kind, group or other bits, two
    links, another owner).
  - **Failed:** io's error.
  - **Stalled:** no answer within the keeper's file deadline.
  - **Too large:** a file larger than a record can be.

  For these four, a grant and a sign-in both fail as unloaded. The
  sign-in fails before its `visit`, so a person is never sent to an
  issuer for a record that cannot be kept. Nothing is replaced unread,
  and nothing a check refused is overwritten.

**Loading again.** An account that holds no record loads again before
it answers its next grant or sign-in. A refresh that fails as sign in
again drops the account's record, whose refresh token is then dead, so
the account holds none and loads again before its next grant. A person who
fixes or removes the file, or signs in from another process, is then heard
without a restart. An account that holds a record never reloads it on its
own: it owns that record, and a store states the record's digest, so a
writer elsewhere shows up as a conflict, a keep that failed. The one
exception is a shared record, which its owner opts into (below): it is read
again under the owner's lock before each write. Each account runs one load
at a time, and requests that arrive during one wait for it.

**A shared record.** An owner whose several processes share one account's
record, each with a component of its own, marks the account's record
shared. Each write of it then runs under the owner's lock, and starts
by reading the record again, so that a refresh token another process
rotated is never spent twice:

- **Before each write,** a refresh's exchange, a sign-in's keep and a
  sign-out's revocation, the component emits `lock`. The owner takes its
  lock, as with io's `Lock` on a directory beside the record, and answers
  `locked`: for an account it keeps, with the record it read under the
  lock, or none; for one kept in private files, the component then loads
  its file again, as above. An owner that cannot take the lock in its own
  time answers busy, and the write fails as busy, a transient failure that
  leaves the account holding what it held; so does a lock with no answer
  within the lock wait.
- **Under the lock,** the component compares what it read with what it
  holds:
  - **a newer generation of the same subject:** it holds that record and
    makes no exchange; a refresh's grant is answered with its token where
    it is valid past the lead, as `granted`, and refreshed under this lock
    where it is not;
  - **no record:** another process signed out. The account holds none, a
    refresh fails its grant as expired, a sign-out ends as signed out with
    nothing left to revoke, and a sign-in goes ahead;
  - **another subject:** another process signed in as someone else. A
    refresh or sign-out fails as another subject, and the account drops
    what it held and loads again before its next grant; a sign-in goes
    ahead, subject to the subject it expects;
  - **otherwise** it makes its exchange and keeps its record, a sign-in's
    at a generation above the one read.
- **Then `unlock`,** once the write is kept or has failed and the
  exchange's sockets have settled; until then the exchange keeps its
  account. Each `locked` is answered by exactly one `unlock`, whatever
  happens meanwhile: a cancel, a removal, a close or an abort. A `locked`
  that arrives for no pending lock is answered by `unlock` at once.
  `closed` ends this: the component answers nothing after it, so a lock the
  owner takes and answers `locked` after `closed` is the owner's to
  release, as it releases any lock it holds when the component is gone.
- **Only writes lock.** A grant, a load and lending never wait for the
  lock; a record another process wrote is heard at this account's next
  write.

## The redirect

- **A public client's redirect** reaches a loopback listener the component
  binds on the redirect's address and port (127.0.0.1 for `localhost`) only
  while a sign-in waits for it. It reads one request head with skein-http's
  server, within its limits, checks the request's URI exactly against the
  registration, answers a small fixed page, "Sign-in received. You can close
  this tab.", and closes the connection. A request for another path, or past
  the limits, is answered with its refusal page, "This is not the registered
  redirect.", and closed, the sign-in still waiting, but for the sign-in's
  own redirect past the redirect bound (*an over-long redirect*, below). The
  listener closes with the sign-in's terminal.
- **The return.** The owner may give a sign-in under way a return location
  (`return`), the address the person's browser goes on to once the listener
  has taken the redirect: the page the person left, in an application that
  sent its own tab to `visit`. With one, the listener answers the redirect
  it takes `303 See Other`, its `Location` the return, with
  `Cache-Control: no-store` and `Referrer-Policy: no-referrer`; with none,
  the small fixed page above. It answers every redirect it takes so,
  whatever the redirect says: the provider's error ends the sign-in, which
  the page gone back to reads from its owner, as it reads a success. For a
  redirect it takes, the listener's answer never says how the sign-in
  ended. Its own over-long redirect instead gets the long-answer page
  below, with no return. A return is the owner's alone: the listener sends
  the browser only where its owner said, never to an address of the
  request's (its Host, its query), and a request it refuses gets no return.
  - **Its bounds:** an absolute `http` or `https` address of at most
    `RETURN_BYTES`, 2048 bytes, of visible ASCII (no space, no control
    byte). One that is not, or one for an account with no sign-in under
    way, is dropped, with no event: a return is a setting, not a request
    with a terminal.
  - **Its life:** it lives as long as its sign-in. A later `return` for
    the same sign-in replaces it; the sign-in's terminal drops it, and a
    new sign-in starts with none. It is never kept: a sign-in its owner
    starts again after a restart has none, and its listener answers the
    fixed page. A confidential client's redirect reaches the owner's own
    server, which answers it as it likes: `return` changes nothing there.
- **A redirect whose port varies** ([client.md](client.md)) binds a fresh
  listener for each sign-in: on port zero, or on its preferred port, and on
  port zero when binding that one fails. The port io reports is the
  sign-in's: the component gives it to the client in `SignIn`, before any
  `visit`. Two sign-ins at once on such a redirect each have a port of
  their own. A redirect whose port does not vary binds only its port, and a
  sign-in that cannot bind it fails before its `visit`.
- **A redirect is taken only when it is the sign-in's,** wherever it comes
  from, the listener or the owner's `redirected`: its address within the
  driver's redirect bound (`redirect_bytes`) and each field the client
  reads within the client's bounds, of visible ASCII, with no fragment and
  no field the client reads given twice; then whatever the client's
  `admits` refuses: its address the one the sign-in bound (the port the
  listener bound among it, for a port that varies), a code or the
  provider's error but not both, an issued client id beside a code, its
  state the sign-in's, and the sign-in still waiting, its deadline not
  reached. The component judges each, and only then does the listener
  answer: a listener holds no state, so it hands up the redirect it read
  and answers as the component says.

  Any other is refused, and the sign-in still waits: the listener answers
  its refusal page, the same for every reason; `redirected` is answered
  `refused`, as another address (`redirect`), another sign-in's state
  (`state`), or not waiting. A redirect at or past the deadline ends the
  sign-in first, as its tick would, and is refused as not waiting. The
  state is the sign-in's alone, drawn fresh for each, at least 24 random
  bytes, and never logged: a client state bound under 32, which would
  draw fewer, makes the component unusable, as its limits. A refusal so
  tells its sender only that its state is not this sign-in's. The owner's
  pastes are bounded as well: after `STATE_REFUSALS`, 4, `redirected`s
  refused for their state, a sign-in refuses every later one as full
  (`Full { bound: 4 }`), and still waits for its listener and its
  deadline. The listener's own refusals are not counted: they are bounded
  by its one connection at a time and its request head's limits.

  `redirected` refuses in this order: closed (a closing component still
  serves a sign-in that waits); another account; a handed-in account
  (`source`); not waiting (no sign-in, its `visit` not yet out, or its
  redirect already taken); full; another address, by the bounds above,
  against the address as bound; the deadline; then what `admits` refuses.
- **An over-long redirect** ends its sign-in, from the listener alone. A
  request head whose Host is the bound authority and whose target is the
  bound path, then its query, with no fragment, is the sign-in's answer
  past the bound when its address is longer than `redirect_bytes` and its
  one `state` field, decoded within the client's state bound, is the
  sign-in's while it waits (the client's `awaits_state`, compared in
  constant time). The component judges it as it judges a redirect, and in
  that step the listener answers `414 URI Too Long`, with no return, and
  the page "This sign-in's answer is longer than *application* accepts. Go
  back to *application* and start the sign-in again.", *application* the
  name its owner gave the component; the sign-in fails as a long redirect,
  naming the address's length and the bound, at once rather than at its
  deadline; and the listener closes once its page is sent. One with another
  state, with no state or two, or for a sign-in no longer waiting, is
  refused as any other, its refusal page, the sign-in still waiting: an
  over-long request ends its own sign-in alone. A pasted redirect past the
  bound is refused as another address (`redirect`), as before: a paste has
  its own terminal. A head past the listener's own head bound is
  skein-http's rejection (414 or 431), the sign-in still waiting; the head
  is sized so that a browser's request for a redirect at the bound fits.
- **One redirect per sign-in.** Taking one leaves waiting in the step that
  takes it: the listener stops listening, a redirect it has read and not
  yet answered is refused, and so is any after it; a later `redirected` is
  refused as not waiting. A sign-in whose browser reaches the listener and
  whose person pastes its address too makes one exchange, with whichever
  the component judged first. Its deadline is its own from its start: no
  redirect, taken or refused, starts a timer.
- **A pasted redirect,** for a public client's sign-in whose browser is on
  another machine than the listener: the provider sends that browser to the
  redirect on its own loopback, where nothing answers. The person copies
  that address, and the owner hands it in (`redirected`) while the sign-in
  waits, once its `visit` is out. `taken` answers it in the step that
  takes it, and the sign-in's terminal follows as for any redirect; a
  confidential owner's `redirected` is answered `taken` the same way. The
  component checks it as the listener's (above), never fetches it, and
  never reads `localhost` for `127.0.0.1` or the reverse. The listener
  stays up meanwhile, so a browser on the engine's machine, or one through
  a tunnel to its port, still returns as before. Nothing of a paste is
  kept: a sign-in a restart ended is started again.
- **A fixed port, one listener at a time.** A sign-in on a redirect whose
  port does not vary binds once any listener of the component's on that
  port has settled, so that an owner that cancels a sign-in and starts
  another at once, as for a person starting again, gets the port, rather
  than a sign-in failed before its `visit`. A sign-in that has ended leaves
  its account at its terminal, while its listener still settles: the
  account admits its next sign-in at once, and that sign-in's listener
  binds once the last listener on the port has settled; a sign-in that
  still holds the owner's lock keeps its account until its sockets have
  settled and it unlocks, since `unlock` names only the account. A listener
  that still settles counts toward the listeners limit.
- **A confidential client's redirect** reaches the owner's web server. The
  owner hands it in (`redirected`), and the component checks it the same
  way.
- **The component never opens a browser:** the owner shows `visit`.

**The redirect's bounds.**

- **The redirect bound holds a full answer.** `redirect_room` gives the
  shortest `redirect_bytes` that holds the registered URI at the client's
  `uri_bytes`, then `?code=` and a code at `code_bytes`, `&scope=` and a
  scope at `scope_bytes`, `&state=` and a state at `state_bytes`, and
  `&client_id=` and an issued client id at `issued_client_bytes`, each
  unescaped: their bounds plus 31 bytes, or none past `u32`. It bounds the
  returning redirect alone, apart from the address the client sends out
  (`url_bytes`).
- **The listener's head holds a browser's request** for a redirect at the
  bound. `listener_head` gives the least `server.head` for it: the request
  line, `GET `, a target of `redirect_bytes` and ` HTTP/1.1` with its line
  end, then `BROWSER_FIELDS`, 8,192 bytes, for a browser's own fields with
  their line ends, the cookies it holds for the loopback host among them,
  and the blank line: 17 bytes past the two. A cookie is not scoped to a
  port, so every loopback application's cookies for `127.0.0.1` reach the
  listener: a browser's navigation fields take about one KiB, and the rest
  holds its cookies.
- `valid` checks neither, since an owner sizes its own redirects: one whose
  profile holds them checks both.
- **The application's name** is the owner's, given when it makes the
  component, for the listener's page: 1 to `APPLICATION_BYTES`, 64, bytes of
  visible ASCII and spaces. Another makes the component unusable as its
  limits do (`Unusable::Limits`).
