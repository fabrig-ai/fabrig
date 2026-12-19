Contract: what a person gives and does to set up a forge in each mode, the files an owned or fake forge's directory holds and who reads them, and who holds each setup credential; a person setting up a forge, their scripts and agents reading the forge's header files, the commands and the engine that pass the handover, and every deployment's trust depend on it.

# A forge's modes, files and credentials

## 1. The modes

| | connected | managed | owned | fake |
|---|---|---|---|---|
| Runs the forge and CI's runner | the person | the person | temper | temper: its fake forge, `temper-box fake forge`, whose CI answers each push itself; no runner |
| Makes temper's bot, its tokens, its access and the webhooks | the person | temper: on Forgejo with a site admin's token, the webhooks on this host alone; on GitHub, an App from temper's manifest | temper, with an admin it makes | temper, with the admin the fake is seeded with |
| temper is given, on Forgejo | the bot's two tokens, pasted; optionally a webhooks' secret | a site admin's token, pasted | the Forgejo and runner binaries, or `"fetched"` for temper's ([fetch.md](fetch.md)); an address on loopback; the person's login and email | an address on loopback; the seed's owner and repositories |
| temper is given, on GitHub | an App's id and its private key, pasted | the person's steps in their browser, from a link temper prints | none: GitHub is never owned | none: the fake is a Forgejo |

- **Fake is owned's layers,** with temper's fake forge in place of
  Forgejo and its runner ([playground](playground/README.md)). What this document and the others say
  of an owned forge's handover, directory, reconcile, records, adoption
  and picker holds of a fake one; what they say of Forgejo's or the
  runner's binaries, `app.ini`, the preparation's command line and the
  person does not. A fake forge
  keeps nothing across its starts but its directory's handover: each
  start serves the seed afresh, and reconcile makes the bot again
  ([playground](playground/README.md)).
- **Per forge.** A deployment may mix them: an owned Forgejo beside a
  connected one, or beside GitHub. The playground's fake forge is made
  only while no real forge is kept ([playground](playground/README.md)). Each owned or fake forge has a directory and an address
  of its own, and a box runs at most one of each kind ([box](box/README.md)).
- **A mode is its forge's record's** ([the forge's protocol](../forge/README.md)), set by the act
  that made the forge: owned by `SetUp`, fake by
  `StartPlayground` ([playground](playground/README.md)), managed by `Connect` with a Forgejo site
  admin's token; a Forgejo connected with its bot's tokens is
  connected (section 3), and so is a managed one whose `AdminToken`
  record is forgotten (below). It is no credential record
  ([credentials.md](../credentials.md)). On
  GitHub, managed and connected end in the same records, and differ only
  in how the App came to be.
- **A mode changes:**
  - owned to managed is not built ([unbuilt.md](unbuilt.md));
  - managed to connected, from the client, "Forget the admin's token":
    the `AdminToken` record is erased, no reconcile runs for the forge,
    and its bot, tokens, id and hooks stay as reconcile last kept them;
    adopting a repository then grants nothing, and the person makes the
    bot a collaborator (section 3);
  - connected to managed is not built: "Connect as its admin" is
    offered on a managed forge alone ([unbuilt.md](unbuilt.md)).

## 2. The layers and their files

The three modes and their layering (each mode makes the inputs of the
one below, and the service always runs connected) are held by skein's
`forge/setup/README.md`, section 3; fake is owned's layer with another forge in
it (section 1). temper's layers, and what passes between them:

```
owned      temper-box forge fetch        ──► the Forgejo and runner binaries, in the cache ([fetch.md](fetch.md))
           temper-box forge prepare      ──► the forge's work path, the runner's, person_password,
                                         admin_token (the handover)
           temper-box forge run          ──► forgejo web (its child on Linux), forgejo-runner daemon (exec'd)
fake       temper-box forge prepare      ──► the forge's directory, admin_token (the handover)
           temper-box fake forge         ──► the fake, seeded with temper-admin and that token 
managed    the engine's setup host   ──► the forge's records (below); takes the handover once
connected  the forge component       ◄── its access, built from the records
```

- **One directory per owned or fake forge,** named by its kind and
  number beneath the data directory, `forge-N` for an owned forge and
  `playground-N` for the playground's fake one, and removed with the
  forge ([box](box/README.md)): private, `0o700`, the user's own and not reached through a link,
  as a worker's root is ([the configuration](../configuration/README.md)). `temper-box forge
  prepare` makes it so when it is absent; a directory that is not so
  refuses the command, naming it. A managed or connected forge has none.
  A fake forge's holds `admin_token` until the engine takes it; `temper-box
  fake forge` reads it before binding ([playground](playground/README.md)). An owned forge's files:

  | File | Made by | Read by | Holds |
  |---|---|---|---|
  | `forgejo/` | prepare | Forgejo, through `run` | Forgejo's work path: `app.ini`, its database, repositories and logs |
  | `runner/` | prepare | the runner, through `run` | the runner's configuration, its registration, its jobs' directories, `secret` |
  | `backups/` | prepare | the person | one dump before each upgrade's migration |
  | `state` | prepare | prepare, `run` | owned's record: the versions prepared, whether the first preparation ended, Forgejo's own secrets |
  | `admin_token` | prepare, when missing | the engine's setup host, once, at start or the box's `started`, and once more on a restart of a box that signs its person in | the handover: temper's admin's token, kept as the forge's `AdminToken` record by `TakeOver`, after whose `Done` the file is removed |
  | `person_password` | prepare | the person | the person's first password on the owned Forgejo |
  | `person_read.header`, `person_write.header` | prepare | the person, or their agent ([ctl](../../client/ctl/README.md)) | the person's two tokens as one header line each, `Authorization: token TOKEN`: one that reads (`read:repository`, `read:issue`, `read:organization`, `read:user`), one that writes (`write:repository`, `write:issue`, `read:organization`, `read:user`) |

- **What the preparation leaves for the engine** is `admin_token`
  alone: the token's text, nothing else, private and written whole;
  made at the first preparation and at each later one that finds it
  missing, which it is once the engine has taken it, and left as it is
  when present.
- **Fetched binaries are the cache's,** not the forge's directory's:
  `<cache>/forgejo/VERSION/forgejo` and
  `<cache>/forgejo-runner/RUNNER_VERSION/forgejo-runner`, shared by
  every owned forge whose binaries are `"fetched"`, written by `temper-box
  forge fetch` alone and fetched again at will ([fetch.md](fetch.md); ../configuration/directories.md
  ).
- **No other credential file is written or read for owned or fake.**
  Their `api_token`, `git_token`, `user` and `webhook_secret` files,
  including any left by an earlier temper, stay unread. Each record is
  written by a plan, `User` as its 8 bytes within a version-1 record
  ([credentials.md](../credentials.md)).
- **Written whole.** Each file is written beside its name and renamed
  over it, private, so a reader never sees half a token.
- **The handover is read** as ../configuration/README.md, section 5 reads a
  secret's file, within `records.value_bytes`: it is the one credential
  file of an owned or fake forge that `temper-box serve` reads.
- **The records, by mode** ([credentials.md](../credentials.md)):

  | Forge | Records |
  |---|---|
  | Forgejo, connected | `ApiToken`, `GitToken`, `User`, `Origin`; `WebhookSecret` when the person gave one |
  | Forgejo, managed, owned or fake | those, and `AdminToken`; `WebhookSecret` drawn by the plan that makes its first hook, on a forge served the listener |
  | GitHub, managed or connected | `AppId`, `AppSlug`, `AppKey`, `User` (the App's bot user), `Accepted`, `Origin`; `AppMade` when a manifest made the App; no `WebhookSecret` |

- **Written by the setup host's plans alone,** each write kept before
  the plan goes on. A value a person pastes is kept by jig until
  its run ends ([credentials.md](../credentials.md)), and is no record.
- **Records made for another forge,** an `Origin` naming another kind
  or address, and unreadable ones, leave that forge not connected,
  named on the deployment's page; nothing is erased, and connecting
  again overwrites them ([credentials.md](../credentials.md)).
- **Nothing passes between the layers** in an argument or the
  environment but the directories' flags and the forge's number; the
  commands read the forge's setup from its group's file ([box](box/README.md)), and with
  none as the box's map says.

## 3. Connected

- **What temper strictly needs** of a connected Forgejo: the bot's API
  token and its git token, and, for webhooks, their secret; the bot's
  id is read with the tokens ([credentials-git-identities.md](../credentials-git-identities.md), [credentials.md](../credentials.md)). The
  scopes (skein's `forge/setup/forgejo.md`, section 2): `read:user`,
  `write:issue` and `write:repository` for the API token;
  `write:repository` and `read:user` for the git token, the second so
  that the setup's plans can ask whose it is (skein's `forge/setup/forgejo.md`,
  1.3, step 3, and 4.6).
- **What the person does:** a Forgejo user for temper, not a site admin;
  its two tokens; its write access to each repository temper will adopt,
  as a collaborator or through a team; optionally, each repository's or
  org's webhook to temper's listener, `http://<listener>/hooks/<number>`,
  with the secret and the events of skein's `forge/README.md`, section 6, and
  Forgejo's `[webhook] ALLOWED_HOST_LIST` letting it reach the listener;
  CI, as each repository has it.
- **Pasted from the client, together** (`Connect` with `ForgejoTokens`;
  `../../client/forge/README.md`, the deployment's page; [ctl](../../client/ctl/README.md)
  ): both tokens, and the secret when given, one value, kept by jig
  until its run ends ([credentials.md](../credentials.md)). Its connect makes
  the forge's record, connected, from the address the person gives, its
  API's host, port and transport, its git and web bases, and its git
  program when given, numbered next ([the forge's protocol](../forge/README.md)), in the connect's
  admission, before any run; or, on a connected Forgejo kept and not
  connected or stopped, connects it again. Any other forge refuses it,
  *not taken*. The setup host's `Check { forge }` (skein's
  `forge/setup/forgejo.md`, 1.6) finds that both answer as one user, not a site
  admin, and writes that user; the routing keeps the tokens and the
  secret as the forge's records, then its `Origin`, and the forge
  connector keeps the user's login as the record's bot ([the forge's protocol](../forge/README.md));
  the page then says "Connected as LOGIN", with its id on an Account
  line. Tokens of two users stop it `OtherUser`, a site admin's
  `BotIsAdmin`, a refused token `Refused`, each named, and the forge
  stays as it was. This form makes no bot, organization, repository or
  hook: the person's user is temper's, as it is.
- **Connected again,** on a kept forge whose `User` is kept, by the same
  user alone: `Check` compares the tokens' user with it, and tokens of
  another user stop it `OtherUser`, nothing kept, the forge as it was.
  A forge's writer is its user, so another user's tokens connect a new
  forge, once this one is removed ([credentials.md](../credentials.md)).
- **Replaced** from the client (`Replace`): a new API token, git token
  or both, and the secret when it changes, one value: `Check` reads each
  pasted token before the forge's record, so a token not pasted is the
  kept one, and finds that both answer as the kept user; each pasted
  item is then kept over the old, and the forge connects with them. A
  stop keeps nothing, and the forge stays as it was.
- **Nothing more is required** ([the forge domain](../../domain/forge/README.md)): polling
  stands in for webhooks, and a project's checks for CI.
- **A connected GitHub** is an App the person made, pasted.

## 4. Credentials

| Credential | Mode | Made by | Kept | Used by |
|---|---|---|---|---|
| a site admin's token | Forgejo, managed; owned; fake | the person, pasted; the preparation, by Forgejo's command line, or drawn for a fake, or the fake from its seed in a document's form ([playground](playground/README.md)) | the `AdminToken` record; an owned or fake forge's handover, until the engine takes it, which a fake forge reads at its start | the setup host alone, while a plan runs: reconcile, `TakeOver`, access at adoption (`Adopt`), and the picker's read (`Reachable`, skein's `forge/setup/forgejo.md`, 1.8) |
| the bot's API and git tokens | Forgejo, every mode | the person, pasted; reconcile | the `ApiToken` and `GitToken` records | the forge component; the identities' table |
| the bot's password | Forgejo, managed, owned, fake | reconcile, random, when it makes the bot | nowhere | nothing |
| temper's admin's password | owned | Forgejo, random | nowhere | nothing |
| the person's first password | owned | Forgejo, random, at the first preparation | `person_password` | the person |
| the runner's secret | owned | the preparation | `runner/secret` | Forgejo's command line; the runner's connection, through the token's file it names |
| Forgejo's own secrets | owned | the preparation | `state`, and `app.ini` | Forgejo |
| the webhooks' secret | Forgejo, every mode | the person, pasted; a setup plan, drawn | the `WebhookSecret` record | the webhooks' listener; Forgejo's hooks |
| a GitHub App's key | GitHub | GitHub, at the manifest's conversion; the person, pasted as PEM | the `AppKey` record, DER; a PEM never | the forge component, for its tokens; the setup host, while a plan runs |
| an installation's token; a GitHub git token | GitHub | the forge component, from the App's key | memory alone | the forge component; git |
| the scripted model's key | the playground | `temper-box init`, random, or the fake LLM from its seed in a document's form ([playground](playground/README.md)) | `demo/llm.key`, or the document's `key` | the fake LLM, its one credential; the service, which carries it at the playground's start for the deployment's scripted account ([playground](playground/README.md)) |

- **Every credential the engine holds is a record** in jig's secrets'
  store ([credentials.md](../credentials.md)), written by the setup host's
  plans; a pasted value is kept by jig until its run ends
  ([credentials.md](../credentials.md)).
- **Least power, kept.** The forge component holds the bot's tokens and
  the webhooks' secret, or the App's key, as in connected, and never an
  admin's token; the bot is never a site admin; the setup host holds the
  admin's token only while a plan that asked for it runs, and drops it
  at its end.
- **No secret in an argument, a URL or a log,** for Forgejo's command
  line as for git ([credentials-git-identities.md](../credentials-git-identities.md)).
- **No new credential to set up from the client:** `temper-box forge
  fetch` sends none and keeps none, its downloads trusted by their
  pinned digests alone ([fetch.md](fetch.md)); the box's pipe carries no secret, a
  failure's reason among its lines ([box](box/README.md)); and the handover is taken as
  at a start.
- **Never across a domain boundary:** the setup host is in the engine's
  protocol layer, below the core, which sees a pasted value's number and
  digest alone; the engine's rules ([credentials.md](../credentials.md)) hold for
  the records and for the handover.
