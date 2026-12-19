# OAuth

## Purpose

Signing people in through an OAuth issuer, keeping and lending their tokens, and being an
OpenID issuer, for any service built on skein. The client runs one exchange as a sans-IO
machine; the accounts driver runs it end to end for an owner (listener, connection, keeping),
so a service writes no listener or token store; the issuer answers a deployment's own clients.
jig's accounts and providers, smith's local service and temper's engine are its owners.

## Ideas

- **Registration and terms:** what a caller tells the client of an issuer: endpoints, client
  id, redirect, scope, optional secret; the terms add parameters, a resource, an issued client
  id, OpenID, required scopes, revocation, sign-in-again error names and a varying port.
- **The exchange:** one sign-in, refresh or revocation per `Client`; demands (`Visit`, `Http`)
  out, events in, one terminal (`Tokens`, `Revoked`, `Failed`). The caller supplies clocks,
  limits and fresh random bytes; the machine draws nothing.
- **The record:** `SavedToken`, access and refresh tokens with expiry, generation and what the
  sign-in proved (issued client id, scopes, subject, ID token); access-only when it has no
  refresh token, lent until it expires and never refreshed.
- **The ID token:** the one token authenticated, RS256 against keys fetched before each visit;
  its subject names the person, its profile claims are words to show.
- **Admission:** `admits` answers whether a redirect would be taken without ending the
  sign-in, so a listener or a pasted address can be refused while the person still signs in.
- **The accounts driver:** numbered accounts, each with a source (sign-in or handed in) and a
  keeper (private files or the owner's store); grants held, refreshed at a lead, wanted
  accounts kept alive, shared records written under the owner's lock.
- **The issuer:** a stateless value whose functions turn requests into bytes; its caller draws,
  keeps and spends codes and access tokens, and decides who is signed in.
- **The fake issuer:** an independent scripted issuer for worlds, minting no token: each answer
  is one its script queues, so a world knows every access token it grants.

## Invariants

- No secret (token, code, verifier, state, nonce, ID token, client secret) reaches a log or a
  record but its own, and the types carrying one omit it from `Debug` (the JSON reader's aside,
  [unbuilt.md](unbuilt.md)); the client secret, state, nonce, code and verifier live only in
  the exchange.
- A record is kept durably before its token is lent; a refresh token is spent at most once,
  across processes too when the record is shared.
- A person is never sent to an issuer whose answer can't be checked or whose record can't be
  kept: such a sign-in fails before its visit.
- A redirect is taken only when it is the sign-in's own (address, state, deadline), once.
- Every input is bounded and refused past its bound; every output is measured before its one
  allocation; no per-process heap sum.
- The issuer sends a browser only where a client's registration names, and never decides who
  is signed in.

## Edges

- [net](../net/README.md): `skein-tls` verifies and signs RS256 for both halves and carries the
  driver's TLS; `skein-http` frames its requests and serves its listener.
- [runtime](../runtime/README.md): io's sockets, private files and `Lock` carry the driver; the
  owner seeds its generator and fires its deadlines.
- [data/codec](../data/codec/README.md): the record's schema and generated code.
- [fakes](../testing/fakes/README.md): the fake issuer, hosted by `skein-fake-peers` beside the fake
  LLM peer; worlds `tests/oauth`, `tests/oauth-accounts` and `tests/oauth-issuer`.
- jig's accounts protocol owns the driver and keeps records in its store; jig's clients'
  provider serves the issuer; temper's person link uses `PublicCode`.

## Decisions

- Sans-IO client, driver as a protocol layer's component: a service writes no listener,
  connection or token store, and worlds drive the real machine.
- The caller draws every random value, so worlds replay.
- The ID token is checked by the one RS256 function in `skein-tls`; no other crypto crate.
- A refresh's ID token isn't signature-checked: its TLS endpoint stands in, and what it gives
  is shown, never trusted.
- Records are a codec schema at version 3, read by the current version alone: an older record
  signs its account in again rather than being converted.
- Granted scopes are reported, not enforced, at sign-in; a grant lacking one is refused.
- Each exchange opens its own connection: exchanges are minutes apart, so a pool would only add
  a keep time.
- The issuer shares no type with the client, so its world checks two readings of the protocol.
- The issuer gives no refresh token, consent, implicit flow or dynamic registration.

## In the code

- `skein-oauth`: `Client`, `Registration`, `Terms`, `SavedToken`, `Failure`; `PublicCode` for
  a hosted public sign-in that yields only who signed in.
- `skein-oauth-codec`: `SavedToken`'s schema and generated code.
- `skein-oauth-accounts`: `Component`, its `Request` and `Event`, `Account`, `Keeper`, `Limits`.
- `skein-oauth-issuer`: `Issuer`, `Authorization`, `TokenRequest`, `Person`.
- `skein-fake-oauth`: the scripted issuer.

## Contracts

- [client.md](client.md): what the client accepts and refuses, its secrets and its record.
- [accounts.md](accounts.md): keeping, lending, the stored form and the redirects taken.
- [issuer.md](issuer.md): what the issuer accepts, refuses, signs and publishes.
- `skein/crates/skein-oauth-codec/schema/oauth-v3.schema`: the saved record's form.

## Open questions

- Binding `[::1]` beside 127.0.0.1 for a `localhost` redirect.
- Device authorization beside the pasted redirect.
- Whether a confidential `https` redirect takes an endpoint's reading of its authority.
- A credential helper as another source of access-only records.
- Signing the fake's ID tokens before a world starts, if a world must own every draw.
- Checking a refresh's ID token, which would fetch keys for refreshes too.
- Whether `login_hint` carries the subject or another claim.
- How `earliest_refresh_at` is written: seconds since the epoch for now.
- A wanted account's refresh interval beyond its lead.
- Whether `return` goes, while no application sends its own tab to `visit`.
- Converting a private file's older record, rather than signing in again.
- The issuer's denial (`access_denied`) for a person its caller refuses.
- Key rotation: a key set of the old key and the new.
- Whether `Refusal::Back`'s `Debug` hides its location, which holds a state.
- Work asked for and not built: [unbuilt.md](unbuilt.md).
