# temper's members for the engine

**`machine`** is no member now: a start refuses it (`moved.md`,
section 3). A forge's place is chosen when it is set up and kept with
it (../setup/place.md): the members below are the forms an owned or
fake forge's setup file and `forge prepare`'s flags take
(../setup/place.md, 3 and 4), and `github`'s are `application.test`'s,
a test's fake GitHub (../setup/place.md, 7). Where the text below says
the machine, read the forge's setup file. Each:

| Member | Type | Bounds | Feeds |
|---|---|---|---|
| `owned` | an object, or absent | ../setup/init.md's owned members: `listen`, a socket address on loopback, unique among the deployment's listeners; `remote`, its remotes' base, `http://` and its `listen` as `temper-box init` writes it; `forgejo` and `runner.binary`, cache paths or `"fetched"`; `runner`, `person`, and the optional `mirror`, `public` and `sign_in`, a client of `engine.clients.provider` (`../openid-provider.md`, 9) | an owned Forgejo's place, which `SetUp` gives its record (../forge/engine.md, 2), and its setup entry and group's steps (../setup/init.md and ../setup/box.md, section 1); absent, no owned forge is offered |
| `fake` | an object, or absent | `listen`, as `owned.listen`; `remote`, `http://` and its `listen`; `git`, a data path, the fake git's link (../setup/init.md, 5) | the playground's fake forge's place and setup entry, its owner `playground` and its repository `widget` (../setup/playground.md), and its git program, which the engine's routing names in each of its repositories' records (../channel.md, section 4); absent, no playground is offered |
| `github` | an object, or `null` | `null` for github.com's: `api.github.com`, port 443, TLS with the machine's roots, remotes under `https://github.com`, pages at `https://github.com`. Otherwise `{"api", "transport", "remote", "web", "git"}`: `api` a socket address or a host's name and port, never an in-process name; `transport` plaintext to a socket address on loopback alone, or `{"tls": {"server_name", "trust"}}`; `remote` and `web` remotes' bases; `git` an optional data path, the git program of its repositories | a GitHub forge's place and git program, which `Connect` gives its record (../forge/engine.md, 2); a value is given only to point at a fake, as temper's tests and `temper box --fake-backends` do (`directories.md`, 1), or at the live tier's relay to github.com (`../../testing/live-tier.md`) |

## 1. Forge addresses, records and credentials

- **A remotes' base** (each part's `remote`, GitHub's `web`, and the
  base a person gives a Forgejo connected as its admin) is an `http` or
  `https` URL: a host, an optional port and an optional path; no user,
  query, fragment or final `/`; `http` only to a loopback host. It is
  the base of each repository's remote, `<base>/<owner>/<name>.git`,
  which the engine's routing makes (../channel.md, section 4), and the
  host segment of the forge's resource paths: its host, with `:port`
  when it names a port.
- **No forge here.** A forge's kind, mode, place, git program, bot
  and number are its record's in temper's store (../forge/engine.md, 1), made
  at runtime: an owned Forgejo's by `SetUp` and the playground's fake
  forge's at its start, each on a place they choose, a GitHub forge's
  from github.com's or a test's by `Connect`, and a Forgejo connected as its admin from
  the address, base and git program the person gives (../setup/reconcile.md, 5).
  A first run's document names no forge.
- **No credential is configured:** a forge's API token, git token,
  webhooks' secret, App's key and user are records, kept from the
  client or by the engine's setup host (../credentials.md, section 2). A
  forge's kind and `api` are its record's, checked against its `Origin`
  row at start: rows made for another kind or address leave the forge
  not connected, named, and erase nothing (../credentials.md, 2.1).
- **Git identities are not configured either:** each kept forge has one,
  its number the forge's, its login and author its record's bot
  (../credentials-git-identities.md, section 1). The largest value an identity can take,
  encoded (../channel.md, section 6), must fit the channel's bound on a
  credential's value, or the start is refused, naming the limit: its
  login and author at their bounds, with a Forgejo forge's token at
  `records.value_bytes`, or a GitHub forge's list at
  `forges.installations` entries, each at its largest (`limits.md`).

## 2. Landing settings and their former member

**`landing`** is no member now: a start refuses it (`moved.md`,
section 3). Each project's way of landing is its home's
`.temper/landing.toml`'s `[landing]`, and its repositories' gates and
tiers each one's `.temper/ci.toml`'s, taken while the engine runs, a
train's shape at its next train (`../../domain/landing-settings.md`,
1.1; `settings-kinds.md`, 1). What follows gives their fields' forms,
bounds and defaults, as the member had them: a project's entry is
`[landing]`'s members with its `gates` as each repository's `ci.toml`.
Where a bullet says a value refuses the start at its member, the
judgement of `.temper/` refuses the file instead, naming its key and
line (`../landing-file.md`, 5; `../ci-file.md`, 5). The landing rules
are kind 1's and each home's file's (`settings.md`). A repository takes
its gates and tiers, and the tries it sets, from its own
`.temper/ci.toml` in these names and forms, and has none without one
(`../ci-file.md`; `../../domain/landing-settings.md`, 1.4).

```
"landing": {
  "projects": [ {"project": u32, "by": "queue" | "turn", "gates": [ gates ]} ]
}
```

- **`by` and `gates`:** how the project lands, `queue` when absent; under
  `turn`, each repository's test gates; and, by either way, its tiers;
  a `gates` entry being
  `{"forge": u16, "repository": u64, "gates": [{"name": string,
  "workflow": string, "ignored": [string], "blocking": boolean,
  "base": boolean, "report": {"artifact": string, "format": "junit" |
  "lines", "fuzzy": string}}],
  "tiers": [{"name": string, "workflow": string, "ignored": [string],
  "artifact": string, "format": "junit" | "lines", "branch": string,
  "span_ms": u64, "description": string}]}`,
  a repository at most once (`../../domain/landing-settings.md`, 1.1;
  `../../domain/after-landing.md`, section 11). A gate's `base`, false
  when absent, says that it reads the base: it is given `temper_base`
  and its key holds the base's tree (`../../domain/landing-proof.md`, 1.1 and
  2.1). A gate's `report`, none when absent, names the artifact its
  failed run uploads and its format, read as a tier's, and `fuzzy`, when
  present, a test name prefix, which the member gives no labels (kind
  5's `matched` and `rest`, `../../domain/landing-search-by-test.md`, 2,
  *Its labels*): the failed tests a landing's repair names
  (`../../domain/landing-proof.md`, 2.3;
  `../../domain/forge/change/repairs.md`, *A landing's repair*). Its
  artifact is bounded as a tier's (below), its `fuzzy` 1 to 64 bytes
  (2026-11-15). A tier's `branch` is the
  branch it follows, by its name on the forge, the repository's landing
  branch when absent, or `goal`, the goals' own branches, a tier that
  judges no landing (`../../domain/after-landing-runs.md`, section 1). Its
  `span_ms` is the least time between the starts of two of its runs on
  one branch, none when absent or 0.
- **A tier's `description`:** what the tier checks, in words written with
  it ("the slow suites"), which its stop's card says
  (`../../domain/forge/change/branch-path.md`) and `see settings gates` reads
  (`../../domain/agent/ask-temper.md`, 1): 1 to 120 bytes of UTF-8 holding no
  control character, none when absent. One empty, past 120 bytes, not
  UTF-8 or holding a control character refuses the start at its member.
  It is the words saved with a tier (`../../draft/whole-story.execution.md`,
  P3e), kept in the repository's `ci.toml` as the tier is
  (`../ci-file.md`, 4), so that whoever writes the tier writes them; Ask temper, which
  proposes no tier, writes none. The engine decides nothing by them.
- **No delivery checks' bound:** the member's `check_timeout_ms`, and
  kind 4's `check_timeout`, are gone (`../hooks.md`, section 5): a
  repository's hooks say their own time in `.temper/hooks/config.toml`
  (`../hooks.md`, 2.3), and a moment it doesn't time has the agent's
  `check_timeout` (`../../domain/agent/charter.md`, section 4).
- **The hooks' ceiling,** the deployment's limit alone, in kind 22
  (`limit-settings.md`, 2.3): `forge.hook_timeout_max_ms`, milliseconds
  from 1,000 to 86,400,000, 3,600,000 in the stock: the longest any
  hook runs, whatever its `.temper/hooks/config.toml` asks, and the
  deadline of each merge and close job (`../hooks.md`, 2.3). The engine
  sends it in every run's and job's items in whole seconds
  (`../wires.md`, 8). `temper ctl` takes and shows it as every limit,
  and `.temper/landing.toml` refuses kind 4's former member, naming the
  limit (`../landing-file.md`, 4; `../../domain/landing-settings.md`, 1.1).
- **The tiers' project settings,** beside `by`, by either way:
  `wait`, `"cleared"` or `"landed"`, `"cleared"` when absent, another
  word refused at its member, `wait`: whether a change into a branch a
  tier follows lives to cleared or ends at landed; `tier_retries`, a
  u8, 2 when absent; `verification_bound_ms`, the
  project's verification bound, a u64, 7,200,000 (two hours) when absent
  (`../../domain/after-landing-runs.md`, section 2, and `../../domain/after-landing.md`, section 6).

## 3. Turn landing settings

- **Prepare under `turn`:** a document that selects `by: turn` needs job
  kind 1 declared: `engine.limits`' `tasks.spec_bytes` at least 16,384 and
  `tasks.result_bytes` at least 4,096. A start below either bound is
  refused, naming the limit, its configured bytes and what the prepare
  job needs. The engine and worker profiles must also hold their carriers
  (`../../domain/worker/jobs.md`). The kind's deadline of 86,400 seconds
  is bound by no limit of the engine's, and a worker that declares kind 1
  with less takes no prepare until it restarts (`../wires.md`, 8).
- **The batch,** beside `by`: `batch`, a u16 from 1 to the deployment's
  `forge.landing_members`, 1 when absent: the most changes a landing
  into a repository's main forms with (`../../domain/landing-turn.md`, section 2, and `../../domain/landing-settings.md`, section 1.1
  ). One past its bounds refuses the start at its
  member, `application.landing.projects[i].batch`, naming
  `forge.landing_members` where it passes that.
- **The trains' way of combining,** beside `by`: `combine`,
  `{"main": "merge" | "squash", "other": "merge" | "squash"}`, how a
  train under `turn` combines each member onto the prefix below, `main` for
  the trains into a repository's main and `other` for those into any
  other branch; a member absent, or `combine` absent, takes its stock,
  `merge` for `main` and `squash` for `other`
  (`../../domain/landing-prepare.md`, 1.2, and `../../domain/landing-settings.md`, 1.1). Another value refuses the
  start at its member, `application.landing.projects[i].combine.main`
  or `.other`.
- **The gates' bound,** beside `by`: `gate_timeout_ms`, a u64 of
  milliseconds from 60,000 to 86,400,000, 3,600,000 (one hour) when
  absent: how long a gate's run may be in flight before it holds its
  landing (`../../domain/landing-proof.md`, 2.1); and `gate_retries`, a u8, 2
  when absent: how many times a runner's fault is dispatched again per
  key (`../../domain/landing-proof.md`, 2.4). One past its bounds refuses
  the start at its member,
  `application.landing.projects[i].gate_timeout_ms` or `.gate_retries`.
- **No merge or close command:** `merge_job` and `close_job` are gone
  (`../hooks.md`, section 5): a repository's `.temper/hooks/merge` and
  `.temper/hooks/close` are its merge and close commands
  (`../tooling.md`, 4.1 and 4.2), and one without them has none.
- **The goal closer's attempts,** beside `by`, by either way:
  `landing_attempts`, a u8 from 1 to 255, 3 when absent: how many of a
  goal closer's changes for one step, its close step's or its land
  step's, may end cancelled or failed, each made again with no one's
  judgement, before the closer asks its goal
  (`../../domain/forge/branches-closer.md`, 1). A project with no landing
  entry has 3. One past its bounds, 0 among them, refuses the start at
  its member, `application.landing.projects[i].landing_attempts`.
- **The turn's project settings,** beside `by`:
  `prepare` and `key`, paths in the project's home, or absent for
  temper's own; `home_revision`, the home's commit they run at;
  `prepare_timeout`; `pins`, a list of `{"downstream": REPOSITORY,
  "upstream": REPOSITORY}`, each a repository as `gates` names one;
  `pins_follow_main`, false when absent; `dependencies_join`, true when
  absent (`../../domain/landing.md`, 4.1, and `../../domain/landing-prepare.md`, 1.3).

## 4. Landing rules

A landing rule, the value of kinds 1 and 2 (`settings-kinds.md`, 1), is a `LandingRule`,
member for member:

| Member | Type | Meaning, and bounds |
|---|---|---|
| `connector` | u16 | the forge connector's number, the one `engine.connectors` names |
| `kind` | u16 | the effect kind the rule governs: 4, the forge's merge, the only kind a landing rule takes |
| `pattern` | jig's pattern, as jig's `rules` and `projects` write one: `{"segments": [string], "last": "exact" or "open", "value": string}` | the resources the rule covers, as jig's authority matches them: the exact base segments, then one more segment equal to `value` (`exact`), or beginning with it, with all below it (`open`). The forge's resource path is `forge`, the forge's host (as `git` gives it), the repository's owner and name, then `branch` and the branch's segments |
| `enforce` | boolean | true makes each criterion below a requirement every landing it covers must meet (jig's `domain/authority.md`, section 10; `../../domain/forge/change/gates.md`, 2); false leaves them to the change procedure alone |
| `ci` | boolean | CI must have passed at the change's head |
| `up_to_date` | boolean | the change's head must contain its base's tip |
| `gates` | list of `{"number": u32, "blocking": boolean, "freshness": "exact" or "clean"}` | the gates every change it covers asks for (`../../domain/forge/change/gates.md`, 1): an agent's review, or one of a repository's checks when it has no CI; at most the forge's `change_policy.gates` |
| `approvals` | list of `{"role": u32, "people": u32, "freshness": "exact" or "clean"}` | `people` distinct people holding `role` in the project approve the change, each by a review on the forge (`../../domain/forge/change/gates.md`, 2) |
| `sets` | list of u8, at most 6 | path sets the rule covers a change by, each a number, 1 to 6, at most once: empty in every rule written now, since a write naming one is refused (`settings-kinds.md`, 1). Empty covers every change into the branches its pattern covers |

- **`freshness`,** a gate's or an approval's, says at which later heads
  a verdict still counts: `exact`, the head it was given at; `clean`,
  every head reached from it by updates temper made that merged cleanly
  (`../../domain/forge/change/gates.md`, 1). It is not jig's freshness of an observed
  requirement, the age within which its facts must have been read: CI,
  gates and approvals are guarded, and up to date is observed with a
  freshness of 0 (`../../domain/forge/change/gates.md`, 2).
- **`sets`** make a rule by path (`../../draft/what-reaches-you.md`,
  section 7): a rule naming sets covers a change into a branch its pattern
  covers only where the change touches one of them at the head judged,
  for its CI, up to date, gates and approvals alike
  (`../../domain/forge/change/gates.md`, 2). A number at which no table
  holds a set counts as touched, and no table holds one for a setting's
  rule, so a rule stored with sets covers every change, never none. An
  `exact` approval asks again at each new head, a clean update's among
  them, so a rule by path on a busy branch wants `clean`
  (`../../domain/forge/queues.md`).
- **Bounds:** a project appears in `projects` at most once, and must be
  one of `engine.projects`; a rule's bounds are those the forge judges
  it by (`settings-kinds.md`, 1).
- **Feeds** `Config.landings`: each project's way, gates, tiers, merge
  job, close job, goal closer's attempts and turn's settings.

## 5. Client listener and credentials

**`clients`:** the clients' listener, which `temper-service` owns
(`../../client/engine.md`), and the browser's bundle it serves
(`../../client/web/serving.md`, 1):

| Member | Type | Bounds | Feeds |
|---|---|---|---|
| `listener` | an address, jig's format | a socket address; on loopback (in `127.0.0.0/8`, or `::1`) in standalone, and wherever `engine.clients` enables the printed link or the approval (jig's `protocol/service.md`, section 3); a fixed port, never 0, for a GitHub forge to be connected | the listener on which jig's clients' component is mounted with jig's default HTTP mapping, under `/jig`; the mapping's Host allow-list; the address of the sign-in links `temper-box serve` prints (`../../client/sign-in.md`, section 1); and temper's forge routes beside it, whose addresses a GitHub App's redirect and setup URLs name (`../../client/README.md`, the routes) |
| `bundle` | an absolute directory, or `null` | a bundle of skein's bundler, built apart (`scripts/bundle.sh`): its page and its digest's directory; its files, and the binary's own, within `clients.bundle_files` and `clients.bundle_bytes` (`limits.md`) | the browser's page and bundle, made at start and served on the clients' listener (`../../client/web/serving.md`, 1): `null` serves the bundle the binary holds (2.6), or, from a binary built without one, the page for no bundle; a directory serves its bundle in place of the binary's. A document naming an old `share/temper/bundle` keeps serving that directory, older than the binary once it is rebuilt: set it to `null` |
| `public` | an origin, or `null` | `https://HOST[:PORT]`: HOST a lower-case DNS name, the port not 443 when written, no user, path, query, fragment or final `/`; `http://` only to a loopback host, for a test; within 253 bytes | the address people's browsers use, behind a TLS proxy (`../sign-in.md`, 2.2): the mapping's Host allow-list holds its host beside the listener's (jig's `Settings.public`, the host with its port where not 443), jig's cookie is `Secure` by it, and every address temper gives out is the origin's: Google's return, a GitHub App's redirect and setup URLs. `null`: the listener's address alone, `public: None` |

- **The printed link and a terminal's approval** are jig's members,
  `engine.clients.link` and `engine.clients.approval` (jig's
  `protocol/configuration-engine.md`, section 1, clients): `temper-box init`'s
  documents, so a box's, and the owned example enable both
  (`../setup/init.md`, 6), the approval being how the TUI signs in from the
  person's browser (`../../client/sign-in.md`, 1.1). Neither runs off
  loopback: a start refuses a clients' listener off loopback in
  standalone (`README.md`, section 2), whichever is enabled, naming
  `application.clients.listener`; the approval absent is the approval
  off, and its ask is refused.
- **A fixed port for a GitHub forge:** a GitHub App's `redirect_url`
  and `setup_url` name the clients' listener's address, and GitHub's API
  cannot change them once the App is made. A GitHub `Connect` on a
  listener at port 0 is refused, naming `application.clients.listener`
  (../forge/engine.md, 1); `temper-box init` writes a fixed port (../setup/init.md, 6).

## 6. People signing in

**`sign_in`:** the people's sign-in with Google (`../sign-in.md`), or
`null` for none, never missing: with `null`, the browser's signed-out
page keeps its printed link's line, and `/sign-in/google` and its return
answer not found.

```
"sign_in": {
  "google": {"provider": 2, "client": "1234-abc.apps.googleusercontent.com",
             "secret": "google-client.secret", "endpoints": null},
  "members": [{"address": "sam@example.com", "login": "sam"}]
}
```

| Member | Type | Bounds | Feeds |
|---|---|---|---|
| `google.provider` | u16 | a provider of jig's `engine.providers` of kind application | the identity's provider, in `Mint` and in jig's `owners` (`../sign-in.md`, section 3) |
| `google.client` | a string | Google's client id: 1 to 256 bytes of visible ASCII | the client's `client_id` |
| `google.secret` | a data path | a secrets' file (`README.md`, section 5), its bytes 1 to `sign_in.secret_bytes`, visible ASCII | the client secret, in the token request's body |
| `google.endpoints` | an object, or `null` | `null` for Google's own (`../sign-in.md`, 3.1); otherwise `{"issuer", "authorization", "token", "keys", "transport"}`, `null` in a deployment; a value is for a test, or any issuer that is not Google, and names no deployment: each an `https` URL, or `http` to a loopback host, within `sign_in.url_bytes`; `transport` as a forge's, `"plaintext"` to loopback alone or `{"tls": {"server_name", "trust"}}`. Each host resolved at start; one that does not resolve refuses the start, naming it | the registration's endpoints and the fetcher's origins (`../sign-in.md`, 6.3) |
| `members` | a list | 1 to `sign_in.members` | who may sign in, each `{"address", "login"}` |
| `members[].address` | a string | 3 to 254 bytes of visible ASCII, one `@` with bytes on both sides; unique among members with ASCII letters folded to lower case | the identity's subject, exactly as written; compared with Google's verified `email`, folded |
| `members[].login` | a string | 1 to 40 bytes of ASCII letters, digits, `-`, `_` and `.`, its first and last a letter or a digit; unique, folded | the login in `Mint`, and the name where Google gives none |
| `forges` | a list, or absent for none | each `{"forge", "client"}`: `forge` a forge's number, as the Forges page and the `temper-box forge` commands name it, `client` the id of one of jig's `engine.clients.provider.clients`, in visible ASCII (the page's metas carry it); each forge and each client at most once; with no provider, refused naming `engine.clients.provider`. The forge, a record, is checked once its records load: a Forgejo, whose browser origin's `/user/oauth2/temper/callback` is exactly the client's `redirect_uri` (`../openid-provider.md`, 7) | the forges that sign their people in through temper (`../openid-provider.md`): the page's `temper-forge-sign-in` metas, "Open Forgejo ↗", an owned Forgejo's `app.ini` (../setup/owned.md, 2) and `temper-box forge sign-in` (../setup/owned-sign-in.md, 1) |

- **jig's owners of Google's provider are members:** each of
  `engine.owners` whose provider is `google.provider` has a member's
  address as its subject, or the start is refused, naming the owner; and
  one of them at least, the first, signs in by the printed link
  (`../sign-in.md`, 2.3).
- **Google's provider is not the link's:** `google.provider` differs
  from `engine.clients`' link provider, or the start is refused, naming
  both.

## 7. Limits and webhook delivery

**`limits`:** temper's profile and overrides (`limits.md`).

**`webhooks`:** the webhooks' listener, the forge component's own
(../forge/README.md, section 4), or `null` for none:

| Member | Type | Bounds | Feeds |
|---|---|---|---|
| `listener` | an address, jig's format | a socket address on loopback (in `127.0.0.0/8`, or `::1`), as the clients' listener's in standalone; unique among the deployment's listeners: neither the clients' listener's nor the machine's owned or fake `listen` (`machine`, above) | the forge component's listener for Forgejo's deliveries, plaintext HTTP on skein's HTTP server, one path per Forgejo forge whose records hold a webhooks' secret (../credentials.md, 2.1), `/hooks/<number>` by the forge's `number`; the URL of each hook the setup's plans make (../setup/reconcile.md); an owned Forgejo's `[webhook] ALLOWED_HOST_LIST` (../setup/owned.md, 2) |

- **A delivery is a hint,** never a fact: polling is the same with
  webhooks or without (../forge/README.md, section 5), and finds what a delivery
  lost, refused or never sent told of.
- **A forge on another host polls:** its deliveries would need TLS on
  the listener (../README.md, section 11; ../setup/README.md, section 9).
- **A GitHub forge has no path:** its hints come from its App's
  delivery log, which the forge component reads, with no address GitHub
  must reach (../forge/README.md, section 4).

## 8. Playground and notifications

**`demo`:** refused since 2026-11-17, the playground's scripted model
being the box's constant (`providers.md`, 4; `moved.md`, 3); what
follows is the member as it was, which the constant keeps: its `llm`, the fake LLM the box runs, with its
port (`listen`), its LLM provider of `engine.llm` (`provider`), its
key's file (`key`) and its scripts (`asked`). Its members, their bounds
and their checks against the document's LLM providers are ../setup/playground.md
's, `temper-fake`'s. `temper-box serve` takes the provider, the key's
path and each script's cue, and reads the key at the playground's start,
which makes the scripted account with it (../setup/playground.md); with `null`,
the playground is not offered.

**`push`:** pushing to people's devices (`../../domain/forge/being-told.md`,
3), absent or `null` for none. Unlike the members above, it may be
missing, so a document written before it reads as it did: absent is
`null`, and nothing is pushed.

```json
"push": {
  "key": "push.key",
  "subject": "mailto:operator@example.com",
  "services": null
}
```

| Member | Type | Bounds | Feeds |
|---|---|---|---|
| `key` | a data path | a secrets' file (`README.md`, section 5), private, 0o600, at most skein's `VAPID_PEM_BYTES`, PKCS#8 PEM of a P-256 key with its public half (skein's `net/push.md`, 3), as `openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-256 -out push.key` writes it; one skein's `Vapid::from_pkcs8_pem` refuses refuses the start, naming the file | each push's VAPID token; its public half, the deployment's read's `push` (`../../client/forge/records.md`) |
| `subject` | a string | a `mailto:` or `https:` URI, 1 to skein's `SUBJECT_BYTES` | each token's `sub`: where a push service may reach the operator |
| `services` | a list, or `null` | `null` for Google's, Mozilla's and Apple's push services, `https://fcm.googleapis.com`, `https://updates.push.services.mozilla.com` and `https://web.push.apple.com`; otherwise 1 to 8 origins, each `https` and a host with an optional port, or `http` to a loopback host, for a test's fake push service | which endpoints a device may name (`AddDevice`'s `service` refusal) and where pushes go; each host resolved when a push is sent, over TLS with the machine's roots for `https` |

- **What else push needs,** none of it configuration: the web client at
  the deployment's name over HTTPS, `clients.public` (`../sign-in.md`,
  section 2), since a browser subscribes only on a secure origin; and
  the key kept for good, since every device subscribed with its public
  half (`../../domain/forge/being-told.md`, 3).

**`mail`:** sending mail, designed and not built
(`../../domain/forge/being-told.md`, 4); absent or `null` for none, as
`push`. On: `host`, a host name; `port`, 465 for TLS from the start or
587 for STARTTLS; `from`, an address of 3 to 254 bytes; `user`, 1 to 256
bytes; `password`, a data path, a secrets' file, private, 0o600. Until
it is built, the start refuses a document naming `mail` as it refuses
any member it doesn't know.

## 9. Configuration passed to the root and components

**What the engine root's `Config` takes,** field by field:

| Field | From |
|---|---|
| `core` | `engine`, by `jig-protocol-config`, with the deployment's id and seed; an omitted `agent_kind_marks` takes temper's stock map (below) |
| `landings` | `application.landing`'s `projects` |
| `kinds_stock` | not configured: the stock defaults of temper's kinds (`stock-settings.md`, 1), which the root gives the forge at each start (`settings-kinds.md`, 1); the retired kinds have none, and the stock's rules are held in code, never stored |
| `forge.writers` | not configured: each forge's writer comes from its connect, its user as the routing tells the root (../credentials.md, section 5) |
| `forge.namespace` | not configured: the root derives it from the deployment's id |
| `identities` | not configured: each kept forge's `GitIdentity { forge, credential }`, its credential the forge's number, comes with its record (../forge/engine.md, 1) |
| `machine` | the test's GitHub place, `application.test.github`, or github.com's; an owned or fake forge's place is chosen at its set-up (../setup/place.md) |
| `playground` | the box's scripted provider, 3, with `setup.deadline_ms`; none outside a box (`providers.md`, 4; ../setup/playground.md) |
| `under_box` | whether `temper-box internal serve` was given `--box` (../setup/box.md, 1) |
| `forge.push` | `application.push`'s `services`, none for absent or `null`, which `AddDevice` judges an endpoint by (`../../domain/forge/being-told.md`, 1) |

**The stock kind marks** are `chat` and `ask-temper` 1, `goal`,
`designer` and `coordinator` 2, `implementer` 3, `reviewer` 4 and
`triager` 5, keyed by the summary's kind names
(`jig/docs/design/domain/engine/views.md`, 7). `designer` and
`coordinator` take goal's mark: they are one agent, so the colour still
says "a goal's agent" while the words tell its run (the user,
2026-12-12); a mark each, with only five, would share another kind's.
The start gives this map as stock settings data, not a rule for charter
or binding names in code. A present `engine.agent_kind_marks` replaces
it whole; absent names take jig's hash
(`jig/docs/design/domain/engine/settings.md`, 1), so a deployment's own
map without the run names gives `designer` 1 and `coordinator` 2.

**The stock run names** name charter `goal`'s runs, `first` `designer`
and `later` `coordinator`, since the stock goal charter's parts make a
designer on `first` (`../../domain/agent/charter.md`, 1). The root gives
this map as the core's `agent_run_names` at each start
(`jig/docs/design/domain/engine/settings.md`, 1, *Agent run names*);
`temper.toml` doesn't set it. A project's charter named `goal` with no
`runs` takes it (`../temper-dir.md`, 3.3), so the stock ways' goals and
a project's own `goal.md` are named so; a client names no kind by a rule
of its own.

Beside the root: the forge component takes each kept forge's number,
kind, address and transport from its record, and its kind's log
origins (../forge/README.md, 2.6), with the access the engine's routing builds
from the forge's credentials (../credentials.md, section 5), and the
webhooks' listener, `webhooks.listener`; the engine's setup host takes
each kept forge's record, with an owned or fake one's setup entry,
and GitHub's place for GitHub's plans (../forge/engine.md, 6); the
identities' table takes each kept forge's identity, its number, login
and author from its record, its value from its forge (../credentials-git-identities.md,
section 1); the engine's routing takes each forge's `git` base and git
program; the clients' listener takes `clients.listener`, and its forge
routes each GitHub forge's `web`.

## 10. Merge command and tier bounds

No setting names a merge command: a repository's `.temper/hooks/merge` is
its own (`../hooks.md`, section 5).

A tier's name is unique among both the gates and tiers of its repository.
Its artifact name is non-empty, at most 32 bytes, and contains no `/`. The
repository's tier count remains bounded by `forge.tiers.tiers` (2026-11-04).
