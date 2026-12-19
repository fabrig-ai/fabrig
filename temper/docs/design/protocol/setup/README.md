# The forge's setup

## Purpose

How a forge comes to be ready for temper, and how a deployment is first
written. A person connects GitHub or a Forgejo they run, or has temper
run Forgejo and its runner itself; temper then keeps its own bot, its
tokens, its access and its webhooks there. It serves the person setting
temper up, from the client, and the engine's forge component, which only
ever runs connected. Two parts are areas of their own: the box that runs
it all on one machine ([box](box/README.md)) and the playground's fake
forge ([playground](playground/README.md)).

## Ideas

- **Modes, per forge.** *Connected*: the person runs and sets up the
  forge and pastes the bot's two tokens, or a GitHub App's id and key.
  *Managed*: the person runs it and pastes a Forgejo site admin's
  token, or on GitHub makes temper's App from its manifest. *Owned*:
  temper runs Forgejo and its runner under the box. *Fake*: the
  playground's, owned's layers with temper's fake forge. A deployment
  may mix them; a mode is its forge's record's, set by the act that made
  it (`SetUp`, `Connect`, `StartPlayground`).
- **Each mode is a layer that makes the inputs of the one below.**
  Owned's preparation makes a Forgejo and an admin's token, managed's
  input, handed over once in the file `admin_token`; managed's plans
  make the bot, its tokens, its id and the webhooks' secret, connected's
  inputs ([forges.md](forges.md)).
- **The records are the interface:** each forge's credentials are
  records in jig's secrets' store, under the forge's number, written by
  the setup host's plans alone ([credentials.md](../credentials.md)).
- **The setup host:** skein's plans (`Reconcile`, `Adopt`, `Create`,
  `Check`, `TakeOver`, `Reachable`, and GitHub's `Manifest`, `Convert`,
  `Install`, `Accept`, `Paste`) run inside the engine on skein's host
  component: per forge one writing plan at once and one `Reachable`
  beside it; another is refused busy, never queued.
- **Reconcile converges at every start** of a managed, owned or fake
  Forgejo, and after a managed connect: the bot made when missing and
  otherwise checked, never edited; its two tokens; each adopted
  repository's access (the bot a collaborator with write) and, on a
  forge the webhooks' listener serves, its hook. Each is made when
  missing, repaired when changed, left alone otherwise.
- **Access at adoption:** `Adopt` grants the bot its access before the
  adoption reads; nothing is granted org-wide. A managed or owned
  forge's picker lists what the site admin sees, read by `Reachable`.
- **Owned is a stock Forgejo,** prepared by machines and run by
  commands: `forge fetch` its pinned binaries ([fetch.md](fetch.md));
  `forge prepare` its `app.ini`, migrations, admin, the person's account
  and the runner's offline registration, with a dump before an
  upgrade's migration; `forge run` Forgejo or its runner; `forge source`
  and `forge sign-in` its sign-in through temper's OpenID provider. Its
  directory is a Forgejo a person can run themselves.
- **A forge's place is chosen at set-up** and kept twice: the record
  keeps the API's address and remotes' base, the setup file what its
  processes need ([setup-file.md](setup-file.md)).
- **A set-up writes as it goes and starts over by removal:** the
  record and the first repository's intent are kept as it goes, and an
  unfinished forge found later is removed and set up again, the cache
  kept. The first repository is made by `Create` after reconcile and
  adopted by a client's act, never by the set-up.
- **GitHub:** one public App per deployment, made by the manifest flow
  through the clients' listener's routes, or pasted; both end in the
  same records. Its hook points at an address that never resolves; its
  changes reach the engine through the App's delivery log, with no
  webhook secret; its reconcile repairs the hook's address alone.
- **Webhooks, polling beneath:** a forge's signed deliveries become
  hints; polling stays the fallback for a delivery lost.
- **Init:** `temper-box init` writes a deployment that starts, with no
  forge, account or credential; `--box` adds the playground's
  directories and its git launcher. `temper box` runs it on an empty
  configuration directory.

## Invariants

- The forge component holds the bot's tokens and the webhooks' secret,
  or the App's key, never an admin's token; the bot is never a site
  admin.
- The setup host holds an admin's token or an App's key only while a
  plan that asked for it runs.
- No secret in an argument, a URL, the environment or a log; every file
  is written whole beside its name and renamed, private.
- A forge's number is never reused; a forge set up again is a new forge.
- A start's reconcile that stops leaves that forge not connected, named
  with its step, until the next start or connect; the rest run on.
- A forge's setup file is written once and never changed.

## Edges

- **The forge protocol** ([forge](../forge/README.md)): the forge's
  records, its component and the routing that runs the setup host.
- **Credentials** ([credentials.md](../credentials.md)): the records'
  forms and the pasted values jig keeps until a run ends.
- **Configuration** ([configuration](../configuration/README.md)): the
  three directories, the `setup.*` limits, the box's `[programs]`.
- **The OpenID provider** ([openid-provider.md](../openid-provider.md)):
  an owned Forgejo's sign-in source.
- **skein's forge setup** ([skein's map](../../../../../skein/docs/design/forge/setup/README.md)):
  the plans, their steps and refusals; `skein-forge` holds the pins.
- **The clients** ([client](../../client/README.md)): the deployment's
  page and `temper ctl` make, connect, replace and remove forges.

## Decisions

- Layers, not one path per mode: the engine runs every mode alike.
- Forgejo's command line, never its web, for owned's preparation: no
  password to script, nothing scraped.
- Binaries from fabrig.ai, packed, trusted by pinned digests alone:
  the upstream sites went away on 2026-11-17 and every new box failed.
- One pin, `skein-forge`'s, for owned, the throwaway and the
  conformance: temper runs the Forgejo whose facts it checked.
- The picker's view is the admin's, since adoption grants the bot.
- GitHub through an App, never the person: the person's own comments
  would read as temper's echoes; a public App installs on any account.
- Every forge's record is made with the bot `temper`, so two
  deployments on one managed forge share a bot login.

## In the code

- `skein-forge-setup`: the plans and the host component;
  `skein-forge`: the setup's documents and Forgejo's pins.
- `temper-forge-setup`: the setup file, the preparation, `app.ini`,
  the runner's files, the processes' specs and the kinds' steps;
  `temper-forge-setup-shell`: their hosts.
- `temper-fetch`, `temper-fetch-shell`: the pinned fetch and its host;
  `temper-launcher`: Claude Code's launcher.
- `temper-engine-domain-forge` (`connect`, `make`, `forges`) and
  `temper-engine-domain-forge-setup`: the acts and the setup's runs;
  `temper-engine-service-component` (`setup`): the host in the engine.
- `temper-engine-shell` (`forge`, `forge_sign_in`): the forge commands.
- `temper-init` and `temper-box-shell` (`init`): what init writes.
- Tests: the service component's setup tests, `testing/temper-box-kit`,
  `testing/temper-github-app`.

## Contracts

- [`forges.md`](forges.md): what each mode is given, a forge's files
  and who holds each credential.
- [`setup-file.md`](setup-file.md): a forge's setup file and
  `forge prepare`'s flags.
- [`fetch.md`](fetch.md): the owned tools' fetch and pins.
- [`box/connect.md`](box/connect.md): connecting a coding agent.
- The commands' reference pages: `temper/crates/temper-docs/help/`.

## Open questions

- A forge whose bot's token is revoked at runtime: stopped and named
  until the next start's reconcile or a managed connect.
- Overrides of `app.ini`, and backups beyond an upgrade's: none.
- Webhooks from another host, which need skein's TLS server side.
- Unbuilt work and the questions awaiting the user:
  [`unbuilt.md`](unbuilt.md).
