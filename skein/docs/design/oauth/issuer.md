Contract: what skein's OpenID issuer, `skein-oauth-issuer`, accepts, refuses, signs and publishes; every client that signs in against an application built on it (Forgejo through jig's provider among them), and the caller that serves its routes, depend on it.

# The OAuth issuer

`skein-oauth-issuer` is the issuer's half of OpenID Connect's
authorization-code flow, beside the client's, `skein-oauth`
([client.md](client.md)): sans-IO, `no_std` with `alloc`, and stateless.
It checks an authorization request against a client's registration,
parses and checks a token request, signs an ID token and encodes the
token's answer, the discovery document, the key set and the userinfo
answer. Codes and access tokens, their drawing, their spending and their
lives, are its caller's: in jig, the clients' component's provider.

## In one page

- **Stateless, a value and functions.** An `Issuer` is built once from
  its settings and checked: its identifier and endpoints, its clients'
  registrations, and its signing key. Only its registrations change
  after, a client added or removed by its caller. Each of its functions
  takes a request's bytes or a grant and gives bytes, and the same inputs
  give the same bytes. It holds no code, token, sign-in or clock.
- **The caller holds what lives.** It draws each code and access token
  from its own randomness, keeps each with what the issuer gave for it
  (the `Authorization`, and the signed-in `Person`), spends a code once,
  expires both, and decides who is signed in. It serves the routes, at
  addresses of its own: the issuer knows them only as the URLs it
  publishes.
- **One flow:** the authorization code, for confidential clients and,
  client by client, public ones, with PKCE S256 always and an exact
  redirect URI. A confidential client authenticates at the token endpoint
  by Basic or by its secret in the body, never both; a public client has
  nothing to check. No refresh token, no consent, no implicit or hybrid
  flow, no dynamic registration.
- **RS256 alone,** signed by `skein_tls::sign_rs256_pkcs8` with the
  issuer's RSA key, PKCS#8, of 2048 to 4096 bits, its size its
  deployment's policy (jig's is 3072); its public half, the key set's
  one JWK, read from the same key by `skein_tls::rs256_public`, its `kid`
  the key's thumbprint. PKCS#1 v1.5 is deterministic, so a world's trace
  does not depend on ring's blinding.
- **Independent of the client.** It shares no type or codec with
  `skein-oauth`: it writes its documents with `skein-json` and reads its
  forms itself, so that its world, the client against it, checks two
  readings of the protocol against each other.
- **Bounded.** Each input is bounded by `Limits` and refused past it;
  each output is measured before it is allocated; `valid` checks the
  limits and derived capacities.

## The issuer and its entities

`Issuer::new(Settings, Limits)` takes the issuer's identifier, its
authorization, token and userinfo endpoints and `jwks_uri`, its clients
(each an id, a secret or none, and one redirect URI), and its key, the
PKCS#8 `PrivateKeyInfo` DER `sign_rs256_pkcs8` takes. `add_client` and
`remove_client` change the clients while it runs.

- **The issuer's identifier and its URLs** are each `https` with a host,
  or `http` on loopback (`127.0.0.1`, `[::1]` or `localhost`, with a
  port) for a replaying tier's world; of visible ASCII, with no fragment,
  no backslash and no userinfo, at most `uri_bytes`. The identifier also
  has no query, and no `/` at its end but the one of an empty path left
  out: `https://temper.example.com`.
- **A client** has an id of 1 to `client_bytes` visible ASCII bytes
  (`0x21` to `0x7e`), unique among the clients; a secret of 1 to
  `client_bytes` bytes, or none; and one redirect URI, under the URLs' rules
  above, compared byte for byte wherever a request names it. There are
  0 to `limits.clients` clients: an issuer with none refuses every
  authorization request as `UnknownClient` until one is added.
- **A registration changes while the issuer runs.** `add_client` checks
  the client under the rules above, as `new` checks a configured one
  (`Invalid` with `new`'s error), and refuses an id already held
  (`Duplicate`) or a client past `limits.clients` (`Full`).
  `remove_client` drops the client with that id, `Unknown` when none
  has it. The issuer keeps no code or token, so its caller drops the
  removed client's codes, access tokens and pending authorizations;
  every other client's grants stand.
- **A client with a secret is confidential, one with none public.** Each is
  so alone: one client's being public changes nothing the issuer asks of
  another. A public client is for a peer that holds no secret worth the
  name, where a fixed value dressed as a secret would only pretend. What
  stands in for it are the rules every client has: S256 always, so that
  only who began the flow can redeem its code, and the exact redirect URI, so
  that the code goes nowhere else. It gives up what a secret would add:
  whoever holds a code and its verifier redeems them, with no proof of being
  that client.
- **The key** is one `sign_rs256_pkcs8` signs with; `new` reads its public
  half with `rs256_public` and refuses a key it gives none for.
- **`Error`**, `new`'s and the encoders': `Limits` (a value past its
  bound, or an unrepresentable derived capacity), `Address` (a
  URL off its rules), `Client` (an id or secret off its rules, a
  repeated id), `Key` (a key `rs256_public` refuses),
  `Claims` (a `Person` off the rules of the ID token below), `Sign`
  (`sign_rs256_pkcs8` gave none for a key it took before).
- **What a request leaves to its caller,** each kept by the caller as it
  chooses: the `Authorization`, with its code; the `Person`, with its code
  and its access token.

## The discovery document and the key set

`issuer.discovery()`, served at `<issuer>/.well-known/openid-configuration`,
and `issuer.key_set()`, served at `jwks_uri`, each `application/json`.
Neither can fail: their sizes are fixed by the settings `new` checked. Their
members, in this order, with no whitespace:

| Member | Value |
|---|---|
| `issuer` | the identifier |
| `authorization_endpoint`, `token_endpoint`, `userinfo_endpoint`, `jwks_uri` | the settings' |
| `response_types_supported` | `["code"]` |
| `response_modes_supported` | `["query"]` |
| `grant_types_supported` | `["authorization_code"]` |
| `subject_types_supported` | `["public"]` |
| `id_token_signing_alg_values_supported` | `["RS256"]` |
| `scopes_supported` | `["openid","profile","email"]` |
| `token_endpoint_auth_methods_supported` | `["client_secret_basic","client_secret_post"]`, with `"none"` after them when a client is public |
| `code_challenge_methods_supported` | `["S256"]` |
| `claims_supported` | `["sub","iss","aud","exp","iat","nonce","preferred_username","email","email_verified","name"]` |

The key set is `{"keys":[JWK]}` with one JWK, its members in this order:
`kty` `"RSA"`, `use` `"sig"`, `alg` `"RS256"`, `kid`, `n`, `e`.

- **`n` and `e`** are the key's modulus and public exponent as
  `rs256_public` gives them, big-endian unsigned with no leading zero
  byte (the modulus's 256 to 512 bytes, 384 for 3072 bits; the
  exponent's 1 to 5, `AQAB` for 65537), each in base64url without
  padding (RFC 7518, 6.3.1).
- **`kid`** is the key's JWK thumbprint (RFC 7638): base64url without
  padding of the SHA-256 (`skein_lib::sha256`) of
  `{"e":"<e>","kty":"RSA","n":"<n>"}`, those bytes exactly, 43
  characters. It names the key, so a key replaced names itself anew,
  and needs no setting.

## The authorization

`issuer.authorize(query)` gives an `Authorization` (the client, its redirect
URI, the state and the nonce when given, and the PKCE S256 challenge, 43
base64url bytes) or a `Refusal`. An `Authorization`'s `Debug` prints
`state_len` and `nonce_len`, never their bytes. A `Refusal` is `Malformed`,
`UnknownClient` or `UnknownRedirect`, never sent back: the caller's page says
so, and goes nowhere; or `Back { location }`, sent back: the address to go
to, the client's redirect URI with the error.

`query` is the authorization request's query, the bytes after `?`, as
the browser sent them. It is read as a form (the token request's reading) and
checked in this order, the first failure answering:

1. **Malformed,** never sent back: past `request_bytes`; a bad `%`
   escape; `client_id` or `redirect_uri` given twice.
2. **UnknownClient:** `client_id` absent, or no client's id.
3. **UnknownRedirect:** `redirect_uri` absent, or not byte for byte that
   client's. From here on, a refusal is sent back to it.
4. `invalid_request`: any other parameter given twice; `response_type`
   absent; `state` or `nonce` past `state_bytes`; `code_challenge_method`
   anything but `S256`, absent included; `code_challenge` not 43
   base64url characters.
5. `unsupported_response_type`: `response_type` anything but `code`.
6. `invalid_scope`: `scope`, split at spaces, holding no `openid`. Its
   other values are not read: `profile` and `email` change no claim, and
   others are ignored (OpenID Connect Core, 3.1.2.1).
7. `request_not_supported`, `request_uri_not_supported`: a `request` or
   a `request_uri` parameter.

Any other parameter (`prompt`, `max_age`, `login_hint`, `response_mode`
`query`) is ignored, and an empty value is an absent one (RFC 6749, 3.1).

- **A refusal sent back** is `Back { location }`: the redirect URI, then
  `?`, or `&` when it holds a query already, then `error=<the error>`,
  then `&state=<state>` when the request gave a state within its bound,
  percent-encoded (RFC 6749, 4.1.2.1).
- **Granted,** the caller decides the rest: whether a person is signed
  in, and which. It draws a code, keeps it with the `Authorization` and
  that person, and sends the browser to `redirect(&authorization,
  &code)`: the redirect URI, then `?` or `&` as above, `code=<code>`,
  and `&state=<state>` when there is one, percent-encoded. The issuer
  never decides a person is signed in, and never sends a browser
  anywhere a client's registration does not name.
- **`redirect` checks what it is given,** since an `Authorization` is a
  plain value its caller may build: a code of 1 to `token_bytes` bytes
  of RFC 6749's visible characters, and a state and a nonce within
  `state_bytes`, else `Limits`; a client among the issuer's and its
  redirect URI byte for byte that client's, else `Client`. An
  authorization `authorize` gave always passes.

## The token request

`issuer.token_request(authorization, content_type, body)` gives a
`TokenRequest` (the client that authenticated; the code, for the caller to
find its code by; and, private, the redirect URI and the PKCE verifier) or a
`TokenError`: `InvalidRequest`, `InvalidClient { header }` (`header`: the
client tried the `Authorization` header), `InvalidGrant` or
`UnsupportedGrantType`.

`authorization` and `content_type` are the request's headers of those
names, `body` its body. `token_request` parses and authenticates, in
this order, the first failure answering:

1. `InvalidRequest`: a content type whose media type is not
   `application/x-www-form-urlencoded` (in any case, parameters after a
   `;` ignored), none included; a body or an `Authorization` header past
   `request_bytes`; a body with a bad `%` escape, or with a parameter given
   twice.
2. `InvalidRequest` for `grant_type` absent; `UnsupportedGrantType` for
   anything but `authorization_code`.
3. **The client:**
   - *with an `Authorization` header:* `Basic`, in any case, one space,
     then the standard base64 alphabet with padding of `<id>:<secret>`,
     each form-encoded (RFC 6749, 2.3.1), split at the first `:`; any
     other scheme or a malformed value is `InvalidClient { header: true
     }`. A `client_secret` in the body beside it is `InvalidRequest`
     (two methods, RFC 6749, 2.3), and a `client_id` in the body that
     is not the header's id, `InvalidRequest`.
   - *without one:* the body's `client_id` and `client_secret`, the id
     absent, or the secret absent for a confidential client, `InvalidClient
     { header: false }`.
   - either way, an id no client has, or a secret not its client's,
     compared in constant time (`skein_lib::sha256::equal`), is
     `InvalidClient` with the same `header`.
   - *a public client:* its id names it, and that is all. Basic's password,
     an empty one among them, or the body's `client_secret`, is read and
     dropped, never compared, since a peer's client library sends what it
     sends: both at once are still `InvalidRequest`.
4. `InvalidRequest`: `code`, `redirect_uri` or `code_verifier` absent; a
   verifier not 43 to 128 of RFC 7636's unreserved characters. A code
   past `token_bytes` is `InvalidGrant`: no code of the caller's is
   that long.

The caller then finds the code: one it never drew, spent or expired is
`InvalidGrant`, with no call to `redeem`. It spends the code on that
first presentation, whatever follows, so that a code is presented once.
`redeem(&request, &authorization)` checks the request against the code's
`Authorization`, each failure `InvalidGrant`: its client is the one that
authenticated; its redirect URI is byte for byte the request's; and the
base64url of the SHA-256 of the request's verifier is its challenge,
compared in constant time.

**Its refusals' answers,** `error.answer()`, an `Answer` of a status, an
optional challenge and a body: `400` with `{"error":"invalid_request"}`,
`{"error":"invalid_grant"}` or `{"error":"unsupported_grant_type"}`; `401`
with `{"error":"invalid_client"}`, and, where `header` is true, a challenge
`Basic` that the caller sends as `WWW-Authenticate` (RFC 6749, 5.2). The
caller sends every token endpoint's answer, its refusals' too, with
`Content-Type: application/json` and `Cache-Control: no-store`.

## The ID token and the token's answer

`issuer.tokens(&authorization, &person, &access, life, wall)` gives the
token's answer. A `Person` is a subject, and optionally a username, an
`Email` (an address and whether it is verified) and a name.

- **The person** is the caller's, as signed in when the code was drawn:
  a subject of 1 to `claim_bytes` bytes, and each other string at most
  `claim_bytes`, each valid UTF-8; else `Claims`. The subject is stable
  for the person and never reassigned (OpenID Connect Core, 2): what it
  is, is the caller's.
- **The access token** is the caller's draw, at least 128 bits of its
  randomness in base64url, 1 to `token_bytes` bytes, kept by the caller
  with the person for `life`; `life` is whole seconds, at least one.
- **The answer:** `{"access_token":"<access>","token_type":"Bearer",
  "expires_in":<life's seconds>,"id_token":"<the ID token>"}`, in that
  order: no refresh token and no `scope` (granted as asked, RFC 6749,
  5.1).
- **The ID token,** a compact JWS: the base64url, without padding, of
  the header `{"alg":"RS256","typ":"JWT","kid":"<kid>"}`, a `.`, of the
  claims, a `.`, and of `sign_rs256_pkcs8`'s signature, as long as the
  modulus, over the two parts and the `.` between them.
- **Its claims,** in this order: `iss` the identifier; `sub` the
  person's subject; `aud` the authorization's client id, a string; `exp`
  the wall's seconds plus `life`'s; `iat` the wall's seconds; `nonce`
  the authorization's, when it had one; then, each where the person has
  it, `preferred_username`, `email`, `email_verified` (a boolean, with
  `email` alone) and `name`. They do not depend on the scopes asked:
  the issuer's clients are its deployment's own, with no consent to
  narrow.

## The userinfo answer

- **`bearer(authorization)`** reads the `Authorization` header of a `GET`
  to the userinfo endpoint: `Bearer`, in any case, one space, then 1 to
  `token_bytes` of RFC 6750's token characters; none otherwise. The
  caller finds the access token's person: one it never drew, or
  expired, is refused.
- **`userinfo(&person)`:** `{"sub":…}`, then `preferred_username`, `email`,
  `email_verified` and `name` as the ID token has them, the same claims for
  the same person, so that a client that compares the two `sub`s, as
  Forgejo's does, finds them equal.
- **`userinfo_refused()`:** `401`, the challenge `Bearer
  error="invalid_token"`, an empty body (RFC 6750, 3.1).
- The caller sends both with `Cache-Control: no-store`, the answer as
  `application/json`.

## Bounds

`Limits` holds `clients`; `uri_bytes` (the identifier, each endpoint, each
redirect URI); `client_bytes` (a client id; a client secret);
`request_bytes` (an authorization's query; a token request's body; an
`Authorization` header); `state_bytes` (a state; a nonce); `token_bytes` (a
code; an access token); and `claim_bytes` (each of a person's subject,
username, address and name).

- **Refused at the entrance:** every input is measured against its
  bound before anything is copied from it, and a form is read in one
  pass, its values decoded into allocations of their final length.
- **Measured, then written:** each document, answer and token is
  measured with `skein-json`'s encoder before its one allocation.
- **`valid`** checks input limits and the capacities needed for their
  escaped and encoded forms. A call allocates nothing that outlives it but
  what it returns; no per-process heap sum is required.
- **Numbers** are the caller's: jig's profiles hold its provider's.

## The properties its fuzz targets hold

The issuer's world, `tests/oauth-issuer`, has four fuzz targets in its
library's `fuzz` module, each with a one-line libFuzzer binary in its
`fuzz/targets/`, seeds in `fuzz/seeds/<target>/` and a dictionary,
`fuzz/oauth.dict`. They hold the properties a reviewer of an issuer asks
first: where a person can be sent, whether a secret is checked, whether a
state survives. Two fixture issuers, built once per process from a published
test key, have two clients each, `client`, confidential, and `public`, each
with its own redirect URI; they differ only in the confidential client's
secret. No target signs. A failure panics with the failed property and the
input that replays it, and a finding is pinned as a step test. Beyond running
to an answer:

- **`authorize`:** the input is an authorization's query. An
  `Authorization` names a registered client, carries that client's
  redirect URI exactly, a challenge of 43 URL-safe bytes, and a state
  and a nonce within `state_bytes`; a `Refusal::Back`'s location begins
  with the named client's registered redirect URI followed by `?` or
  `&`, so that no input sends a person anywhere else; the same query
  gives the same answer twice.
- **`token`:** the input is the `Authorization` header's value up to its
  first LF, the `Content-Type` up to the second, and the body, an empty
  part an absent header. A `TokenRequest` names a registered client and
  its code is within `token_bytes`. The same input goes to the second
  issuer: a `TokenRequest` for the confidential client from both is a
  failure, since one of them holds another secret; a public client's
  from both is right.
- **`bearer`:** the input is the `Authorization` header's value. A token
  returned is non-empty, within `token_bytes`, and the header after
  `Bearer`, in any case, and one space.
- **`state`:** a round trip, the one target that writes its own query.
  Its first byte n splits the rest: the state is the next n bytes, the
  nonce the remainder. The target writes a valid authorization query for
  `client` with them, each percent-encoded by an encoder of its own. A
  query past `request_bytes` is refused `Malformed` before its state is
  read. Within it, with both within `state_bytes`, the authorization
  carries exactly that state and nonce, an empty one being absent, and
  `redirect` with a fixed code gives a location whose query, read back by
  the target's own decoder, holds that code and that state; with either
  past it, the answer is a refusal sent back with `invalid_request`, its
  state echoed only as The authorization says.

The test keys are published ones, never a secret: RFC 7515's Appendix A.2
key and RFC 9500's `testRSA2048`, each a PKCS#8 DER fixture beside the tests
naming its source. An application's own tests, from its key file's loader
up, use a 3072-bit key generated in their scratch directory instead.
