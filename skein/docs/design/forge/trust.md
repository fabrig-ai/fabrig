Contract: how skein's forge kit holds a forge's credentials and what it trusts of what reaches it; a service that hands it access, the setup that makes that access, and a forge's hooks depend on it.

# The forge kit: credentials and trust

What `skein-forge-connection` does with the secrets its owner hands it, and what it
believes of what a forge sends back. The dialects' documents are GitHub's and
Forgejo's wire and belong to them; this is the kit's own part.

## 1. Access

- **What it is:** `Access { credential, user, webhook_secret }`. The credential
  is `Credential::Token(Secret)` for Forgejo and `Credential::App { id, key }`
  for GitHub. `user` is the forge user id the credential must stand for, never
  0. `webhook_secret` is the hook's, on a forge with one.
- **Handed at runtime.** The component reads no file and no configuration: the
  owner hands each forge's access by `connect`, as the first access, a
  replacement or a reconnect after a stop alike. A forge with no access runs no
  start, and each of its calls is answered `NotConnected` at once, cost 0; so is
  each call to a stopped forge, and to a forge whose replacement was refused,
  until its next connect.
- **Checked at connect, before any io.** A connect is refused, `stopped`,
  `Invalid`, naming the value, for:
  - a token that is empty, past `token_bytes`, or holds a byte below `0x20`
    other than tab, or `0x7f`;
  - an App key past `key_bytes`, or that `skein_tls::rs256_public_pkcs1` does
    not read as a 2048-bit RSA key's PKCS#1 DER (the key is parsed, not used
    to sign);
  - a credential of the other dialect's kind;
  - a user of 0;
  - a webhook secret on a GitHub forge, on a forge with no listener, or one
    empty or past `hook_secret_bytes`.
- **One user per forge.** A connect whose user differs from the access the
  forge holds is refused, naming the user. Each forge's start reads who its
  credential stands for (Forgejo's user read, GitHub's bot viewer) and stops
  that forge alone, never the component, on another user or another `4xx`. So
  the owner never acts as a second user on one forge, and its client refuses a
  second writer. The component never holds an admin's token.
- **A replacement ends what the old access began, as a revocation would.** An
  exchange already written is heard to its end, so a write that reached the
  forge is answered. A call's next step is not sent on the old access: the call
  ends `Forbidden`. The old access is dropped, not kept.

## 2. Credentials

- **How each renders:** Forgejo's token as `Authorization: token <t>`; GitHub's
  as `Authorization: Bearer <t>`, a JSON Web Token's or an installation
  token's as the plan's step says.
- **It reaches no one:** no record, request line, fact, hint or event carries a
  credential, nothing logs it, and no entry point returns it. The one exception
  is git's token, handed to the owner alone (section 4).
- **A token is never renewed:** Forgejo's is held until it is replaced.
- **Expired or revoked,** a credential reads as `Forbidden` on every call.

## 3. A GitHub App's key and its JSON Web Token

- **The key** is the App's RSA private key, 2048 bits, as PKCS#1
  `RSAPrivateKey` DER, at most `key_bytes`, held as a `Secret`.
- **The token** (`skein_forge::github::jwt`): the unpadded base64url of the
  header `{"alg":"RS256","typ":"JWT"}`, a `.`, the unpadded base64url of the
  claims `{"iat":<issued>,"exp":<expires>,"iss":"<app>"}`, a `.`, and the
  signature's unpadded base64url. The times are whole seconds since the epoch,
  rounded down; the App's id is decimal. No token is made whose `exp` is not
  after its `iat`, or more than 600 seconds after it, or whose length passes
  `JWT_BYTES` (512).
- **Its times:** issued at the wall clock less 60 seconds, expiring 600 seconds
  after that, so 540 seconds from its signing.
- **Signed locally,** RS256 by `skein_tls::sign_rs256`, with no request.
  Reused until less than the call `deadline` of its life is left, then signed
  anew, so no request goes out on a token that ends before its deadline.
- **A key that will not sign** stops the forge before any request goes out on
  it. A `401` on the token stops the forge, `KeyRefused`.

## 4. An installation's tokens

- **Chosen by account.** A call takes the token of the accepted installation
  for its repository's owner; a call that names no repository takes the
  accepted installation used most recently. An account with no accepted
  installation is refused at once, `NotInstalled`, cost 0; a suspended one,
  `Forbidden`. The owner says which installations it accepts.
- **Minted** by `POST /app/installations/<id>/access_tokens` on the JSON Web
  Token, in one of three scopes: `Full`, with no body, for the API; `Contents`,
  `{"permissions":{"contents":"write"}}`; or `Workflows`,
  `{"permissions":{"contents":"write","workflows":"write"}}`.
- **Renewed by the component,** due `renew_before` its expiry. The expiry is
  turned into the component's own time once, when the mint is heard
  (`expires_at` less the wall clock, from the monotonic now), so a wall that
  jumps later moves no due time. A call needing a token while its mint runs
  waits within its own deadline; the new value replaces the old, which is not
  kept.
- **A mint refused:** `401` stops the forge, `KeyRefused`; `403` or `404` reads
  the installations again; a `Workflows` mint answered `422` takes that
  installation's Workflows as none and mints again as `Contents`; any other
  `4xx` but `429` stops the forge, `TokenRefused`, naming the installation and
  the status. Anything else is asked again.
- **A `401` in a call** on an installation's token ends that call `Forbidden`,
  and the component mints that installation's tokens anew, once for the
  token refused.
- **Git's token** is minted beside the API's, `Workflows` where the
  installation reads Workflows to write and `Contents` otherwise, and handed up
  at each mint as `Event::GitToken { forge, installation, account, token,
  expires }`. The component keeps only its expiry, to renew it; the owner holds
  the value for git, as a git identity whose login is `x-access-token`, and
  drops it when the installation is deleted, suspended or no longer accepted.
- **The narrowing is not a boundary:** GitHub lets a `Contents` token open
  issues as the bot for its hour, though it refuses it an edit (the fact
  `token-narrowed-creates-not-edits`). The narrowing stays.

## 5. Deliveries

A delivery is a reason to read, never a fact: the client's polling finds
whatever one lost, refused or never sent told of, and no decision rests on one.

- **The listener** is a socket of the component's own on loopback, plaintext
  HTTP on skein-http's server, at the owner's address. A forge's path is
  `/hooks/<number>`, its number in decimal with no sign and no leading zero,
  within 16 bits. A forge's secret comes only with the listener.
- **Its head is checked in this order;** a refusal is answered, its body
  discarded, and the connection closed:

  | The request | Answer |
  |---|---|
  | a head skein-http's server itself refuses | the server's own answer |
  | a path that names no forge, or a forge with no secret | `404` |
  | a method other than `POST` | `405` |
  | no `X-Forgejo-Signature`, or one that is not 64 lowercase hexadecimal digits | `403`, its body unread |

- **Verified as it streams.** The HMAC-SHA256 of the body, keyed by the forge's
  secret, is computed as the body arrives (`skein_lib::sha256::Hmac`), and the
  body is decoded at the same time into the few fields its hint reads. Nothing
  of it is believed until the whole body is read and the signature, in
  lowercase hexadecimal, holds, compared by `sha256::equal` in constant time.

  | A body | Answer | Hint |
  |---|---|---|
  | longer than `hook_body_bytes` | `413` | none |
  | with a wrong signature | `403` | none |
  | verified, and malformed | `400` | none |
  | verified | `204` | the delivery's, if its event maps to one |

  Each answer but `204` closes the connection. A request not read within
  `hook_deadline` closes with no answer.
- **Answered first:** once verified, the `204` is queued, and only then does the
  hint go up, so the forge never waits on the owner's work.
- **A GitHub forge has no path,** and its access holds no secret: its App's hook
  points at no listener, and the component reads the App's delivery log
  instead, on the JSON Web Token over TLS. A logged delivery's payload comes
  back re-encoded, so no HMAC is checked: it is trusted by its channel.

## 6. A job log's redirect

GitHub answers a job log's read with a redirect to a signed address on another
host.

- **Followed once,** and only to an origin of the forge's: one the owner
  listed, or one of a family the owner gave, matched on TLS, the whole host in
  ASCII case, and the port. With none listed and no family, a job's log is
  refused at once, at no cost.
- **To any other host,** a lookalike among them, the call fails `Refused`, and
  `Fact::Origin` names the origin for the owner's log.
- **The request carries no credential,** runs with TLS to the origin's host
  under the forge's trust, at an address the owner resolved. A redirect answered
  by a redirect fails `Unavailable`.
