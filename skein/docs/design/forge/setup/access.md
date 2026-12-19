Contract: what a person does by hand to set up a forge for a service, the secrets setup handles and where each sits, and the bytes of the items an owner keeps; people setting up a forge, the owners that keep the items (temper's service and its stores), and those stores across versions depend on it.

# Setting up a forge: what a person does, and the secrets

The map of the area is [`README.md`](README.md). The words below are exact: the code in
`skein-forge-setup` changes with them.

## What a person does by hand

### Forgejo, connected

The person runs the forge and makes the access:

- a forge user for the service, **not a site admin**;
- its two tokens, both of that user: the API token with `read:user`, `write:issue` and
  `write:repository`; git's with `write:repository` and `read:user`, so that setup can ask whose
  it is;
- its write access to each repository the service works on, as a collaborator or through a team;
- optionally, each repository's or org's webhook to the service's listener, JSON and active, with
  the webhooks' secret and the events of `skein_forge::forgejo::delivery::SUBSCRIBED`, and
  Forgejo's `[webhook] ALLOWED_HOST_LIST` letting it reach the listener. A repository with no hook
  is polled.

`Check` takes the two tokens as the person gave them: `GET /api/v1/user` with each must answer the
same user (`OtherUser`, naming `api` or `git`, otherwise), one that is no site admin
(`BotIsAdmin`). Replacing the tokens must answer as the user the forge already has.

### Forgejo, managed

The person gives a site admin's token, once, with four scopes: `write:admin`, `read:user`,
`write:organization` and `write:repository`. A token that is no site admin's stops a run
`NotAdmin`; a missing scope answers `403`, and the run stops `Refused(403)` at the step that sent
it. What Forgejo's API does not change stays the person's: the webhooks' `ALLOWED_HOST_LIST`, and
whether Actions are enabled.

A connected forge made managed keeps its user: reconcile is given its login as the bot's and takes
it over when its full name carries the mark, `<word>:bot`, found whole; it refuses it `Unmarked`
otherwise, so a login written wrong never takes over a person's account.

### Forgejo, owned

Nothing by hand. The forge's preparation leaves an admin's token in a handover file; `TakeOver`
checks it as a site admin's, keeps it as the admin's token, and deletes each of the admin's other
tokens, all but the one whose last eight characters are the taken token's. The owner removes the
file after `Done`, never before.

### GitHub

- **Made by its manifest:** the person's browser posts the manifest to GitHub, for their own
  account or an org's; the App is public and owned by that account, and the person may rename it
  there. The person then installs it through the service's link, choosing its repositories on
  GitHub's page.
- **Made by the person, pasted:** the person makes an App and pastes its id and private key, a
  PEM `RSA PRIVATE KEY` block. The service checks that the key signs for that id, names what the
  App lacks, sets its hook when permitted, and the person installs it through the service's link.
  Replacing the key is the same paste, with the id kept.
- **What the App needs:** the permissions of `skein_forge::github::setup::PERMISSIONS` and the
  events of `skein_forge::github::setup::EVENTS`, never administration to write. A lacking one is
  named, never refused: the person grants it on the App's page.
- **Installations:** only those the service accepted are used: by the state its install link
  drew, or, with none, by the person's own act under their sign-in. Another account may install a
  public App; its installation stays unused until accepted. A stray is uninstalled only when the
  owner permits it (`uninstall_strays`) and it is older than `state_life`; temper never permits it.

## The secrets, and where each sits

| Secret | Made by | Where it sits |
|---|---|---|
| The admin's token | the person, or an owned forge's preparation | `AdminToken`, kept by the owner; read by the setup host alone |
| The API and git tokens | reconcile, by the admin's token; or the person | `ApiToken`, `GitToken`, kept by the owner |
| The bot's password | reconcile, from 32 drawn bytes as 64 lowercase hex | nowhere: sent once when the bot is made |
| Forgejo's webhooks' secret | setup, from 32 drawn bytes as 64 lowercase hex; or the person | `WebhookSecret`, kept by the owner |
| The App's private key | GitHub's conversion, or the person's paste | `AppKey`, as DER, kept by the owner |
| A pasted key | the person | `Pasted`, read once, never written |
| A GitHub state | the host, from 16 drawn bytes as 32 lowercase hex | the host's memory alone |
| An installation's token | minted on the App's JWT for one picker page | nowhere: dropped when the page answers |

- **The admin's token** is asked for once and stays after setup. The host holds it, and the App's
  key, only while a run that asked for it runs. The forge component never holds it, and no request
  of the running service carries it. Forgetting it makes the forge connected: the bot, its tokens
  and its id stay.
- **A kept token stays** while `GET /api/v1/user` with it answers as the bot; otherwise reconcile
  deletes the bot's token of that name and makes it again. Setup never uses the bot's password and
  never signs in as the bot. The bot is never a site admin.
- **Forgejo's webhooks' secret** is drawn only when none is kept, and only for a listener on
  loopback; with none, or one elsewhere, no hook is made and no secret drawn. Forgejo never shows
  a hook's secret.
- **GitHub keeps no webhooks' secret:** the App's hook is at `https://<slug>.invalid/`, and the
  conversion's webhook secret and OAuth client's id and secret are not kept.
- **A JWT is the host's:** signed with the App's key for each request, issued a minute in the past
  and valid ten minutes; a plan never holds one. A key that will not sign sends nothing.
- **A state** binds a browser's return to the forge and the plan that takes it, `Convert` or
  `Accept`; it lives `state_life`, at most an hour, at most `states` of them, the oldest going
  first; it is used when its plan starts, whatever its end; a restart forgets it.
- **On the wire:** a request carries no credential; the host puts its authority in the header,
  `token <value>` for Forgejo, `Bearer <jwt>` for the App, `Bearer <value>` for an installation's
  token. Plaintext goes to a loopback address alone; any other forge is reached over TLS.
- **Never shown:** a failure names its forge, step, subject and why, never a secret; no secret is
  in a plan's sends' or replies' `Debug`, or in the trace. A refusal's body is read only for a
  `Migrate`, and never on a `401`, whose body may echo the token.

## The items' bytes

An item is a value a plan reads or writes, named by what it is. The owner keeps each where it
chooses, durably and privately, and hands back the bytes it was given, unchanged; it keeps each
written item before it answers `Written`, and acts on a plan's end only after. An empty value is
none, for every item.

| Item | Bytes |
|---|---|
| `AdminToken`, `ApiToken`, `GitToken`, `WebhookSecret` | the token's or the secret's text: 1 to `token_bytes` bytes, each visible ASCII (0x21 to 0x7e) |
| `User` | the identity's forge user id: 8 bytes, little-endian, never 0 |
| `AppId` | the App's id: 8 bytes, little-endian, never 0 |
| `AppMade` | the id of the App a manifest's conversion made: 8 bytes, little-endian, never 0. `Convert` alone writes it, first of its writes, and no plan reads it |
| `AppSlug` | the App's slug: 1 to `name_bytes` bytes of `a-z`, `0-9` and `-`, the first not `-` |
| `AppKey` | the App's key, PKCS#1 `RSAPrivateKey` DER: one DER SEQUENCE of minimal definite length, at most `key_bytes` |
| `Accepted` | the accepted installations' ids, 8 bytes each, little-endian, nonzero, ascending and distinct, at most `installations`; empty is none |
| `Pasted` | a pasted key's PEM: 1 to twice `key_bytes` bytes, each visible ASCII, a space, `\n` or `\r`; read once, never written |
| `Copying` | the mark that a `Copy`'s `Migrate` was sent: the one byte `1`, one per `Copy`, kept with the owner's record of that copy |

- **The crate decodes each** (`skein_forge_setup::item`): one total function per item, from its
  bytes to its value, none for bytes that break the table.
- **`AppMade` is a mark for the owner to compare:** equal to `AppId`, the App kept is the one a
  manifest made; the kit compares nothing and decides nothing from it. A paste writes no `AppMade`
  and clears none.
- **A change to an item's bytes is a new item,** never new bytes for an old one. The owner's own
  records, its forge's kind and address among them, are its own.
