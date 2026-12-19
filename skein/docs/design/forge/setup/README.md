# Setting up a forge

## Purpose

`skein-forge-setup` makes a code forge ready for a service. It ends with an access: the identity
the service acts as, its API and git credentials, the repositories it may write, and for Forgejo
the hooks that deliver to its listener. It serves an owner, temper's service today, which keeps
what setup writes and builds the access the forge component reads. What a person does by hand and
the secrets setup handles are the contract [`access.md`](access.md).

## Ideas

- **A plan** is a pure step machine: `Begin` first, then one event in and at most one need out:
  a `Send`, a `Read` or `Write` of an item, a `Draw` of random bytes, or the end, `Done` with an
  outcome or `Stop` with a failure. It names no host, reads no file and opens no socket; an event
  it did not ask for ends it `Unexpected`.
- **Modes, per forge, layered:** *connected*, the person makes the access; *managed*, the service
  makes it with an authority the person gives (a Forgejo site admin's token, or a GitHub App made
  by its manifest); *owned*, the service runs Forgejo on loopback and sets up as managed with the
  admin's token it takes over. Each mode makes the values the one below reads; the service is the
  same in every mode. Only Forgejo can be owned.
- **Forgejo's plans:** `Reconcile` (seven steps in a fixed order: the admin, the bot, its two
  tokens, its id, an owned forge's orgs, each adopted repository's access, the person's id);
  `Adopt` (one repository's access, by id or path); `Check` (connected's tokens); `TakeOver` (an
  owned forge's admin's token); `Create` (a first repository); `Copy` (a public repository, by
  Forgejo's own migration); `Reachable` (one picker page).
- **GitHub's plans:** `Manifest`, `Convert`, `Install`, `Accept`, `Reconcile` (the App's checks),
  `Paste`, `Reachable` (an installation's repositories) and `WelcomeRepository` (one proved
  repository of a named installation).
- **The bot and its mark:** Forgejo's bot carries `<word>:bot` in its full name, found whole;
  each service on a forge has its own word, bot, collaborators and hooks.
- **Items** are the values a plan reads or writes, named by what they are, never placed: the owner
  keeps them and the crate decodes them.
- **Given values, not configuration:** the owner gives each forge's settings (the bot's login and
  email, the tokens' names, the word, orgs, the listener's address, GitHub's two permissions
  `repair_hook` and `uninstall_strays`) and the limits, and checks them at its start with the
  crate's checks. A refusal names a `Place`, never a value's content.
- **The host component** runs plans inside the service, in skein's component shape: `Runs` holds
  the plans and their rules (admission, deadlines, states, draws, items); `Sender` is their
  transport (connections, waiting for a forge that is down, signing an App's JWT); `Host` wires
  the two. Forges are added and removed while it runs.

## Invariants

- Each step reads first and writes only where the forge differs. A second run with nothing changed
  writes nothing to the owner, and to Forgejo only each adopted repository's hook, deleted and
  made again.
- A forge has at most one writing run at once and one `Reachable` beside it; another, or one past
  `runs` live runs, stops at once `Busy`.
- Each run ends once, `Done` or `Stop`, within `deadline`, a `Copy` within `copy_deadline`; the
  limits keep `backoff <= backoff_max < deadline <= copy_deadline`.
- The host retries a run's first request on a `Down` or a 5xx, backing off, until the run's
  deadline; after the first answer a `Down` stops the run.
- A failure is `{forge, step, subject, why}` and shows no secret; it leaves each value written
  whole and valid.
- The owner keeps a written item before answering `Written`, and acts on a plan's end only after,
  so a browser is answered only on what a restart would find.
- A `Copy` never deletes or adopts a repository it did not start: its `Copying` mark tells them
  apart.
- A forge removed ends its runs at once, aborts its connections and forgets its states.

## Edges

- **Reads:** `skein-forge`'s Forgejo and GitHub dialects (requests, documents, decoders, the JWT's
  input, the wanted permissions and events), skein-lib and skein-json; the host adds skein-io,
  `skein-link`, skein-http's client and skein-tls's client and RS256 signing, as the forge
  component does ([forge](../README.md)).
- **Read by:** temper's forge setup, which gives the settings, keeps the items, runs the host and
  builds the access; the forge component reads that access and never the admin's token.
- **Fakes and worlds:** `skein-fake-forge-setup` plays the plans in memory over the fake forge's
  domain for temper's worlds; skein's setup world (`skein/tests/forge/setup`) plays the host over
  HTTP bytes against the fake forge.
- **The forges' facts:** the conformance suite records what the plans rely on of Forgejo on the
  throwaway Forgejo at the pin (`skein/tests/forge/conformance/facts.txt`), and reads GitHub only
  through a probe App, changing nothing of it.

## Decisions

- The forge is reconcile's record: it keeps none of its own, so access a person removed is
  repaired at the next start.
- A Forgejo hook is made again, never patched: Forgejo keeps the secret a hook was made with.
- Hooks only for a listener on loopback: a forge elsewhere would post to its own loopback; such a
  forge is polled.
- The admin's token is read by the setup host alone, so no request of the running service carries
  it.
- GitHub's App hook points at `https://<slug>.invalid/`: a deployment needs no address GitHub can
  reach and keeps no secret; the component reads the App's delivery log.
- An App's lacking permissions are named, never refused: GitHub asks the person to approve.
- Waiting for a forge is the host's, not the plan's, so a host starts beside Forgejo with no
  readiness probe.
- `Copy` uses Forgejo's migration: no byte of the source passes through the host and no git
  credential is made; its one long exchange has its own deadline.
- Pickers page by number from 1: neither forge's listing has a keyset.
- Plans apart from their transport: an owner with its own transport, or a test, holds `Runs`
  alone and answers each send with a decoded reply.
- An item's bytes are a stored format: a change is a new item.
- An owned Forgejo's preparation (its settings, migrations, the runner, upgrades' dumps) stays the
  service's, since one service runs a forge.

## In the code

- `skein-forge-setup`: `plan` (`Need`, `Event`, `Reply`, `Outcome`, `Failure`, `Stage`, `Why`),
  `item` (`Item` and its decoders), the Forgejo plans (`reconcile`, `adopt`, `check`,
  `take_over`, `create`, `copy`, `reachable`, with `given` and `limits`), `github`, and `host`
  (`Host`, `Runs`, `Sender`, `Plan`, `Request`, `Event`, `Settings`, `Limits`).
- `skein-fake-forge-setup`: `FakeHost`.
- Tests: the crate's step tests; skein's setup world, its fuzzy runs and its memory ceiling in
  `skein/tests/forge/setup`; the conformance in `skein/tests/forge/conformance`.

## Contracts

- [`access.md`](access.md): what a person does by hand on a forge, the secrets setup handles and
  where they sit, and the items' bytes.

## Open questions

- What was asked and isn't built: [`unbuilt.md`](unbuilt.md).
- Interpreting the identity answers (a person's id, an App's account, `AppMade`): for now the
  owner decides what they mean; the kit keeps no person link and decides nothing from them.
- An owned Forgejo's preparation moves into the Forgejo plan when a second service runs a forge.
