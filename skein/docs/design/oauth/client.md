Contract: what skein's OAuth client, `skein-oauth`, accepts and refuses, how it holds tokens and secrets, and its saved record; the accounts driver ([accounts.md](accounts.md)), every service that signs people in or lends their tokens through it, and the records they keep depend on it.

# The OAuth client

`skein-oauth` is a bounded, sans-IO OAuth client for one exchange at a
time. It prepares authorization-code sign-in, refresh and revocation
requests, accepts the resulting HTTP answers, and hands token records to its
caller. It knows no account, provider, token store, browser, or service
policy, and discovers nothing but an issuer's published keys (The ID token,
below). The caller supplies endpoints, client registration, clocks, limits,
and fresh random bytes. It owns the redirect listener, HTTP/TLS connection,
durability, and the decision to grant a token after keeping it.

The client covers refresh; public sign-in with PKCE and a loopback redirect;
and confidential sign-in with a client secret and the web's redirect. Where a
registration asks for them, it also covers a client id the issuer issues at
the first sign-in, an OpenID ID token checked against the issuer's published
keys, and revocation. Its records may also be access-only, never refreshed: a
token obtained elsewhere, or a sign-in's whose issuer gave no refresh token.
Device authorization is outside this component.

The protocol choices follow [RFC 7636](https://www.rfc-editor.org/rfc/rfc7636.html),
[RFC 8252](https://www.rfc-editor.org/rfc/rfc8252.html), and
[RFC 9700](https://www.rfc-editor.org/rfc/rfc9700.html); the issuer's terms
follow [OpenID Connect Core 1.0](https://openid.net/specs/openid-connect-core-1_0.html)
for the ID token and its checks,
[RFC 7009](https://www.rfc-editor.org/rfc/rfc7009.html) for revocation and
[RFC 8707](https://www.rfc-editor.org/rfc/rfc8707.html) for the resource.

## The registration and its endpoints

The caller supplies a `Registration` with an authorization URL, token
endpoint, client id, redirect URI, requested scope, token wire format, and
optional client secret. The authorization URL and token endpoint are `https`,
with a host and no userinfo, or `http` on a numeric loopback address
(`127.0.0.1` or `[::1]`) for an issuer on the same machine, such as a
replaying tier's fake; none holds a fragment. It admits one `Client` machine
for an exchange. The endpoint binding is kept through the exchange; a
redirect cannot choose a new token endpoint. A caller using multiple issuers
keeps each sign-in bound to its issuer and redirect; the machine never infers
an issuer from the redirect or token response.

**A public client's redirect URI** is `http://127.0.0.1:PORT/path`,
`http://[::1]:PORT/path`, or `http://localhost:PORT/path`, the last for an
issuer that registered its public client with that name, as some do. The path
is present, and the port is explicit and not zero, except where it varies
(below). A `localhost` redirect is bound to 127.0.0.1 and never resolved: the
name is a spelling the issuer requires, not an address to look up. It is
compared exactly, byte for byte with the registered URI, in the registration
and in the browser's redirect: the redirect's authority must be
`localhost:PORT` as registered, so `127.0.0.1:PORT`, `localhost.`,
`localhost.example`, another case, another port or another path is refused
before the machine sees the query. The caller's loopback listener is bound
before the sign-in and stays bound while it awaits the redirect.

A public client whose redirect does not vary may instead have a fixed
`https` redirect, for a caller that serves its own redirect: printable ASCII,
a host with no userinfo and a path, never a `localhost` name or a loopback
address. The accounts driver takes only loopback redirects for a public
client.

**A confidential client** has a secret supplied beside its registration. Its
redirect URI is `https`, or `http` on loopback, written as a public client's
is, for a caller that serves its sign-in on its own loopback address; the
caller's server receives it, never a listener of the client's, and its port
never varies. An `https` redirect is read by its scheme alone, and the issuer
matches it against its registration.

The caller routes the browser's redirect to the same in-progress client and
checks the request's actual URI against the bound redirect URI before giving
its query parameters to the machine.

**A registration's additions.** A registration may also carry one optional
value, the issuer's terms; a registration without it is exactly the one
above. The terms are:

- **parameters added to the authorization URL,** each a name of at least
  one byte and a value, which may be empty, sent on every sign-in, or only
  on a new registration;
- **a resource,** sent in the authorization URL, the code exchange and
  every refresh (RFC 8707);
- **an issued client id:** the registration's client id is then only the
  entry point of a new registration, and the issuer issues the client id
  that every later request carries;
- **OpenID:** the issuer's identifier, and its key set's URL, configured or
  found in the issuer's metadata, and the profile claims to read; the client
  then asks for an ID token and checks it;
- **the scopes that must be granted,** among those requested;
- **a revocation endpoint;**
- **the error names that mean sign in again,** each of at least one byte,
  beside `invalid_grant`;
- **a redirect whose port varies** (below).

Every endpoint the terms name, the metadata's and the key set's among them,
is `https`, or `http` on loopback, as the token endpoint is.

**A redirect whose port varies,** for an issuer that accepts any port on its
loopback redirect (RFC 8252, section 7.3). Only a `127.0.0.1` or `[::1]`
redirect may vary; a `localhost` one never does, since its issuer compares it
byte for byte. Its port is zero, meaning any free port, or a preferred port,
used when it can be bound. Each sign-in is given the port its listener bound,
and that port replaces the registration's for the sign-in: the authorization
URL, the redirect's check and the code exchange all carry the same URI, and a
redirect to any other port is refused. A redirect whose port does not vary is
bound as written, or the sign-in fails. A confidential client's redirect
never varies: its registration refuses a varying port.

`Client` owns only a sign-in or refresh in progress: its registration, private
state value and optional PKCE verifier, one authorization code or prior token
record, deadlines, retry count, and at most one pending HTTP exchange. It
does not own an account table. The caller may create several clients, under
its own admission cap. One accepted exchange emits one terminal `Tokens`,
`Revoked` or `Failed`; `Visit` and `Http` are demands, not terminals.

## The saved record

Token and authorization-code bytes are opaque secrets. The saved record,
`SavedToken`, holds the access token, the refresh token if it has one, the
expiry, the caller's opaque record name and generation, and optional bounded
claim metadata; and, each where the exchange gave one, the issued client id,
the granted scopes, the subject, the ID token and the earliest refresh time.
It never contains a client secret, state, nonce, code, or PKCE verifier. The
ID token is a secret as the tokens are: it is kept only to be sent back as a
hint, and never logged.

**Its stored form is a schema's:** the versioned record `SavedToken` of the
family `skein-oauth`, at version 3, in `skein-oauth-codec`'s
`schema/oauth-v3.schema`, beside the code generated from it
(`skein/crates/skein-oauth-codec/schema/oauth-v3.schema`). The client writes
and reads version 3 alone. A record of another version, the version-2 form
and the older hand-written `SKOT` form among them, is unreadable
(`DecodeError::Version`), and its account signs in again. How a keeper holds
it, and the schema's ceilings beside the caller's limits, are
[accounts.md](accounts.md)'s (Keeping records).

The caller keeps a candidate record durably before lending its access token.
On refresh, an omitted replacement refresh token preserves the previous one,
and generation increases once. A crash before keeping a rotated record may
leave the old refresh token unusable; the caller reports that according to its
own policy. Under a registration whose client id is issued, a refresh of a
record without an issued client id fails as `Refused`, since it would carry
the entry point's client id.

An **access-only record** has no refresh token. It holds a token obtained
elsewhere and handed in by the caller, such as another program's sign-in that
the caller may read but must not rotate: a shared refresh token, once
rotated, would sign the other program out. A sign-in whose token answer
carries no refresh token, as an OpenID issuer's may for a scope without
offline access (RFC 6749, section 5.1, makes it optional), gives an
access-only record too, holding what the sign-in gave beside it: the issued
client id, the granted scopes, the subject and the ID token. An access-only
record has no refresh state, so no refresh can be asked of it; it is lent
until it expires, and only its source renews it: a sign-in's, by signing in
again.

## Sign-in and refresh

The public flow uses a fresh transaction-specific verifier of 43–128
unreserved ASCII bytes, and `S256`: base64url without padding of SHA-256 over
the verifier. The verifier is supplied by the caller's seeded cryptographic
generator; the machine never draws entropy. It also takes an independent
fresh state value. The authorization URL carries `response_type=code`, client
id, registered redirect URI, state, requested scope, challenge, and
`code_challenge_method=S256`; and, where the registration's terms ask, its
added parameters, the resource, a nonce and the hints of signing in again.
`Visit` gives the URL to the caller to show or open.

**Each sign-in's own values** come in its `SignIn` event, so that the
machine draws nothing and keeps nothing between attempts: the state, the
verifier and, for OpenID, the nonce, each fresh from the caller's generator;
the redirect with the port its listener bound; and, when the caller holds a
record of the account, that record's issued client id, ID token and subject,
for signing in again. The registration holds what every attempt shares: its
added parameters and its resource. An authorization URL that carries an ID
token is a secret, as the URL's state is.

The confidential flow carries the same state and redirect binding. It uses
its client secret in the token exchange. PKCE with `S256` is enabled when the
registration says the issuer supports it (`pkce_for_confidential`); this is
recommended even for confidential clients. The secret never enters the
authorization URL. The caller presents the `Visit` URL through its web
sign-in flow.

On redirect, the client compares the returned state in constant time with
the in-progress state, refuses duplicates or missing parameters, and consumes
the code only once. OAuth `error` on a matching redirect ends the sign-in as
`Refused`. A wrong state or redirect URI is refused without an HTTP exchange.
The machine sends a bounded POST to the configured token endpoint with
`grant_type=authorization_code`, code, client id, redirect URI, plus verifier
for PKCE and secret for a confidential client. Refresh sends
`grant_type=refresh_token`, client id, prior refresh token, and client secret
when needed. Both carry the resource where the registration has one, and the
issued client id where it is issued. The caller chooses JSON or form encoding
for this endpoint; both encoders measure before allocating. The response is a
bounded JSON token or error document. Unknown extension fields are ignored
only within the document, nesting, token-count, and string bounds.
Recognized fields may not occur twice. The bearer token type is checked
before a record is returned.

Refresh receives a complete prior record's refresh state, which only a record
with a refresh token has. It does not start two exchanges for the same record;
the caller serializes each account's refreshes. A response yields a candidate
with an absolute expiry calculated from the injected wall clock, shortened by
any read-only JWT `exp` claim the caller requested. `remaining` is
recalculated when durability completes or when a grant is encoded. A JWT
claim read from an access token is metadata from a token obtained at the
configured endpoint, never proof of authentication. The one token this crate
authenticates is an OpenID ID token, only as The ID token says, and it never
uses claims to choose an issuer or account.

A token response's earliest refresh time (`earliest_refresh_at`), where it
gives one, is kept in the record, and no refresh is asked before it. Its
granted scopes are the response's `scope`, or the requested scope where the
response has none (RFC 6749, section 5.1); a refresh that names none keeps
the record's.

### A client id the issuer issues

A registration whose client id is issued signs in in one of two forms, chosen
by whether the caller holds a record of the account with an issued client id:

- **A new registration,** with no such record: the authorization URL
  carries the registration's client id, the entry point, and the added
  parameters sent on every sign-in and those sent only on a new
  registration (such as a name hint).
- **Signing in again,** with such a record: the URL carries the issued
  client id, the added parameters sent on every sign-in and none of the
  others, and, from the record, `id_token_hint` with its ID token and
  `login_hint` with its subject.

The redirect then carries the issued `client_id` beside `code` and `state`.
The machine reads it from a redirect whose state matched, within the client
id's bound. A matching redirect without it is an incomplete registration: the
sign-in fails as `Incomplete`, and no exchange is made. Signing in again keeps
the client id the redirect gives, which is the record's unless the issuer
issued another. The code exchange, every refresh and the revocation carry the
issued client id, never the entry point, and the record keeps it.

### The ID token

A registration with OpenID asks for an ID token: its requested scope includes
`openid`, and its authorization URL carries the sign-in's nonce.

- **The keys come first.** Before the visit, the machine fetches the
  issuer's keys with bounded GETs: the key set at its configured URL, or
  else the issuer's metadata (`<issuer>/.well-known/openid-configuration`)
  and then the key set its `jwks_uri` names. A metadata document whose
  `issuer` differs from the registration's is refused. A sign-in whose keys
  cannot be fetched or read fails before its `Visit`, so a person is never
  sent to an issuer whose answer cannot be checked. The keys are held for
  that sign-in only: sign-ins are rare, and a key set held longer would need
  an expiry of its own.
- **The code exchange's answer must carry an ID token,** a compact JWS,
  checked before `Tokens` is emitted:
  - **its signature** is RS256 (RSASSA-PKCS1-v1_5 with SHA-256) only, by
    the key whose `kid` its header names, or by the key set's one RSA
    signing key where the header names none. Any other `alg`, `none` among
    them, is refused. A key is an RSA JWK (`kty` `RSA`, with `n` and `e`)
    whose `use` is `sig` or absent, of 2048 bits up to the limits' modulus
    bound, at most 8192; other keys in the set are ignored.
  - **its claims:** `iss` equals the registration's issuer; `aud` holds the
    client id the exchange used, and `azp`, where `aud` holds several,
    equals it; `exp` is after the injected wall clock, less the skew the
    limits allow; `nonce` equals the sign-in's, compared in constant time;
    and `sub` is present, within its bound.
  - **its subject,** `sub`, becomes the record's subject, and the token
    itself the record's ID token. An email is never a subject.
- **The profile claims its caller asks for.** A registration's OpenID terms
  name which of `email` and `name` to read; no other claim is read, and none
  unless asked. `Tokens` carries what was read, beside the record and never in
  it, and nothing reads them to choose an issuer or account: they are words to
  show.
  - **`email`** is read only where `email_verified` is `true`, or the string
    `"true"`, as some issuers write it;
  - **each is reported or absent, and never fails the check:** a claim that is
    missing, repeated, not a string, empty, past 255 bytes or holding a control
    byte is absent.
- **Granted scopes are reported, not enforced here.** A sign-in that was
  granted fewer scopes than the registration requires still returns its
  record, and `Tokens` names the missing ones; the caller decides. A person
  who declines part of a grant has still signed in.
- **A refresh's ID token** has no signature check, and the record keeps the
  sign-in's. Where the registration asks for profile claims, they are read
  from it when its `iss` equals the registration's issuer, its `aud` and
  `azp` hold as above, its `exp` is after the wall clock less the skew, it
  carries a `nonce` claim, which is not compared, having no sign-in's to
  compare with, and its `sub` equals the record's subject. The answer came
  straight from the configured token endpoint, whose TLS stands in for the
  signature (OpenID Connect Core, 3.1.3.7), and what it gives is shown, never
  trusted. A refresh with no ID token, or with one that fails any of these,
  reads nothing and is not failed for it.

The check is the one cryptography this crate does. It runs in `skein-tls`,
over rustls's ring provider, which the workspace already builds for TLS: the
client depends on `skein-tls` for this check alone, and names no ring or
rustls type. RSA verification draws no randomness and reads no clock, so the
machine stays deterministic.

### Revocation

A registration with a revocation endpoint can revoke a record's refresh
token (RFC 7009): a bounded form POST with `token`,
`token_type_hint=refresh_token`, the client id (the issued one where it is
issued) and the client secret where there is one. A 200 answer, empty or
not, means revoked. Any other answer, or none within the attempt budget,
leaves it unconfirmed, and the terminal, `Revoked`, says which. The caller
forgets the record either way. An access-only record has no refresh token and
is never revoked by the client.

### A hosted public sign-in

`PublicCode` is a public sign-in for a caller that serves its own fixed
redirect and wants only who signed in, not a token record: no secret, no
terms, form encoding, PKCE `S256`, and a state and a nonce of at least 16
bytes each. Its token POST carries no client secret, and its answer's only
use is `CheckIdentity::verify`: the ID token checked as above against the
issuer named by the caller's pinned discovery endpoint (`discovery_issuer`)
and the keys of its pinned key set (`SigningKeys`), with no skew, giving the
subject and the `preferred_username`, which it requires. No URL the discovery
document names is followed. The caller admits its redirect by `admits`: the
exact redirect URI and its state, compared in constant time.

## Deadlines, retries and starts

`step` consumes one event and writes bounded requests. Every deadline is
compared with an injected monotonic `Time`; wall time is used only to
calculate saved expiry and check an ID token's `exp`. The caller bounds the
absolute sign-in time, each HTTP attempt, retry count and backoff ceiling. No
delay extends the absolute deadline. An HTTP outcome says whether a request
was proved unsent, may have been sent, or received a response. A POST is
retried only when it was proved unsent, or answered `429`, and only while the
whole attempt budget and its backoff fit before the absolute deadline; the
backoff doubles from its base to the configured ceiling, and is at least the
answer's `Retry-After`. A POST that may have been sent is never retried by the
machine: a rotating refresh token may already be spent, and a refresh after an
ambiguous send is the caller's policy. A GET for the issuer's metadata or keys
carries no secret and is retried as a transient failure, its deadline's
included.

`admits` is a question, not an event: it answers whether a redirect, at a
time, would be taken by `Redirected`, by the checks `Redirected` makes before
it ends the sign-in or sends the exchange, in their order: not waiting (any
state but awaiting the redirect, or the deadline reached), another address
(the URI not the one the sign-in bound; a code and an error both; neither; no
issued client id beside a code, where one is issued), or another state
(compared in constant time). A redirect it admits with an error is taken, and
ends the sign-in as `Redirected` does. It changes nothing, so its caller can
refuse a redirect without ending the sign-in. It takes the redirect's values
as its caller decoded them (`Redirect`: the address without its query, the
state, and the code, error and client id when given; an empty one counts as
not given), and answers why it would not take them (`Inadmissible`:
`NotWaiting`, `Address` or `State`). One check serves both, so they cannot
differ. A caller that hands `Redirected` a redirect without asking still ends
the sign-in on it: another address or state, or the deadline, as
`InvalidRedirect`; a code and an error both, or neither, as `Malformed`; no
issued client id as `Incomplete`. `awaits_state` answers whether a sign-in
waits, before its deadline, for a redirect with that state, compared in
constant time.

`Cancel` in any active state emits one `Cancelled` failure. An event for a
different exchange cannot complete the current one. A late redirect, HTTP
answer or tick after the terminal is ignored, until an explicit `Reset`. A
successful token response consumes the code or refresh attempt; it is never
replayed by the machine. The caller can start another sign-in after a
failure with a new state and verifier.

A start in any state but idle is refused in that step and changes nothing:
the exchange it found goes on, its terminal still to come, and a finished
client still waits for its reset. A refused `SignIn` or `Refresh` emits
`Failed` with `Limit`, a refused `Revoke` emits `Revoked`, unconfirmed. The
caller dispatches each step's output before the next, so a terminal in a
start's own output answers that start, and no caller is left waiting on a
start the client did not take. A `Revoke` takes the record whose refresh
token it revokes; `Revoked` is its terminal, confirmed or not, and only a
cancellation ends it as `Failed`.

## Failures and secrets

`Failure` names why an exchange ended:

- **`Refused`:** an authorization code or refresh grant was rejected or
  revoked (`invalid_grant`), or the matching redirect returned an error: the
  person signs in again. A status alone does not prove a grant was revoked.
  **The names a registration adds** are `Refused` as `invalid_grant` is,
  whatever the status they come with: an issuer's terminal refresh errors,
  such as `invalid_refresh_token`, `token_expired`, `refresh_token_expired`,
  `refresh_token_invalidated` and `refresh_token_reused`. Only the error name
  decides; a status with no name decides as below.
- **`ClientRejected`:** client authentication failed (`invalid_client`,
  `unauthorized_client`, or a bare 401 or 403), so a wrong server
  registration is not presented as a person's revoked grant.
- **`RateLimited`** (with the answer's retry delay; a 429, `slow_down` or
  `rate_limit_exceeded`), **`TimedOut`** (server failures, a deadline, or the
  attempt budget spent) and **`Unavailable`** (a request proved unsent): the
  transient failures, which a later exchange may cure.
- **`Malformed`:** a bounded peer answer failed syntax, required-field, type,
  duplicate-field, or token checks.
- **`Unverified`** names the ID-token check that failed (`Check`): the keys
  (not fetched, unreadable, or none that fits), the signature, the issuer,
  the audience, the expiry, the nonce, or a missing ID token or subject. It is
  the issuer's fault or an attacker's, never the person's: nothing of the
  sign-in is returned, and its code is spent.
- **`Incomplete`** is a matching redirect without the issued client id,
  handed to `Redirected` without asking `admits`: no exchange is made, and
  the person signs in again.
- **`InvalidRedirect`** and **`Limit`** identify local admission failures;
  **`Cancelled`**, the caller's cancel.

Untrusted descriptions are never placed in a domain record or log. Every
public type carrying a token, authorization code, verifier, state, nonce, ID
token or client secret omits its bytes from `Debug` and logs: a `Secret`
prints its length, an HTTP request or answer its body's; the JSON reader's `Json` and `Collector`, which hold a token answer only
while the machine reads it, are the exception, and derive `Debug` over their
bytes. HTTP request bodies and headers that contain them are treated as
secrets by the owner. Authorization URLs contain state, challenge and nonce,
and when signing in again an ID token, and are handed only to the person's
visit flow; the URL is not a durable record. Error descriptions and JWT
claims are untrusted metadata. A record's `subject`, `metadata`,
`granted_scopes` and `issued_client_id`, and a redirect's address without its
query, its `error` and its `client_id`, are no credential, and print as they
came. Only an authenticated TLS token endpoint, or an `http` one on loopback,
can supply a usable bearer token.

## Bounds

`ClientLimits` and the record's `Limits` cap authorization URL, endpoint and
redirect URI, client id and secret, scope, state, verifier, code, request
body, response document, JSON depth and tokens, string, access and refresh
tokens, error detail, record, and optional JWT payload bytes. For the
issuer's terms they also cap, in one sum, the added parameters' names and
values and the added error names; and the resource, issued client id, nonce,
subject, granted scopes, ID token, the metadata and key-set documents, the
keys a set holds, and an RSA modulus of 2048 to at most 8192 bits; and the
skew allowed on an ID token's expiry. Encoders measure the complete escaped
URL or body before allocating. Readers reject overflow before storing. A
registration whose terms hold an empty parameter name or an empty error name
is refused as `Limit`: each entry then holds at least one byte of the terms'
sum, so that sum also bounds how many entries there are. `client_valid`
checks that the limits are representable; the client and its common data
have no per-process heap sum. The maximum output per step is one demand plus
one terminal in the case where an answer completes an exchange.
