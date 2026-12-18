Contract: the configuration document an engine and a worker read at start, as far as jig defines it; every application's startup, the documents its operators write, and `jig-protocol-config`'s readers depend on it.

# Configuration

What an engine and a worker are told when they start, as far as jig
defines its shape: how the document is read and checked, how an
application composes jig's part with its own, its paths, files and
secrets, a first start and every later one, and jig's part for a worker.
jig's part for an engine is [`configuration-engine.md`](configuration-engine.md),
the templates [`configuration-templates.md`](configuration-templates.md), and the
limits [`limits.md`](limits.md).

Every member's name, type, bound and whether it is required is in
`jig/crates/jig-protocol-config/src/members.rs` (`SHAPES` and `MEMBERS`),
whose tests hold each row to a member its decoder takes, and each member
a decoder asks for to a row; an application prints its reference pages
from it. This document keeps what the table can't say.

## Reading

- **Read once, before the loop.** A process's shell reads its
  configuration file whole, within a bound, with skein's startup kit,
  and parses it before io starts. Nothing is read again while the
  process runs: a change of the document is a restart. Settings change at
  runtime, in the store (below).
- **JSON, strict.** The file is a JSON document read with skein's JSON
  reader. Unknown fields, missing fields, values past their bounds and
  duplicate names refuse the start, saying which.
- **One document per process, composed like its root.** The
  application's configuration is one object, with a member for jig's
  part and one for each of its connectors and its own children.
  `jig-protocol-config` parses jig's part (`engine` and `engine_over`
  for an engine's, `worker` and `worker_over` for a worker's); the
  application parses its own; its startup code hands each child its
  part, as its root hands each child its limits.
- **Typed, then checked whole.** Parsing yields plain values of jig's
  domain and protocol vocabularies. A check then runs across them: names
  unique, numbers that refer to something configured, limits whose edge
  bounds are representable. A configuration that fails it never starts
  the loop.
- **Problems name their path.** Each problem names its path in the
  document and what is wrong; the reader keeps the first 32 (`PROBLEMS`)
  and only counts the rest.
- **It reads no file.** `jig-protocol-config` resolves each path member
  against the directories its caller gives, by joining their names, and
  reports every file the configuration names (`files`, `worker_files`),
  resolved, so a startup reads each where its row says. It yields jig's
  own plain values only, and links neither smith nor skein's LLM crates;
  an application with agents turns the endpoints and charters it yields
  into smith's and skein's types in its startup.
- **No version.** The document carries no format version: unknown
  members refuse the start.

## Settings and fixed members

- **What lives in the store is not configuration.** Projects, their
  names, policies and roles, parties and their pools, workers, and LLM
  accounts with their keys and records are the store's, changed by
  parties' requests. Configuration seeds projects, their names, their
  policies and their parties' roles on a deployment's first start only;
  resources and homes come by adoption after it.
- **Settings are the binary's defaults with the store's changes over
  them:** charters, templates, the policies projects are made from, the
  rules, models and LLM providers. The application says where the
  defaults come from (`Defaults`):
  - `Document`: the document's `charters`, `templates`, `policies` and
    `rules`, and its `llm` models and providers, are the defaults, and
    the store's changes lie over them;
  - `Passed`: the application passes its own when it builds the engine,
    and those four members are refused, each naming its path and that
    its setting lives in the store, so that no document seems to
    configure what it does not; `llm` keeps its endpoints and providers,
    and its `models` and each provider's `models` are refused the same
    way;
  - `PassedProviders`: as `Passed`, and the LLM providers too: the
    `llm` member is refused whole.
- **An application may fix members** as its constants, so that its
  documents stop carrying values nobody changes, passing them to the
  parser as it passes its settings' defaults:
  - **What may be fixed,** each on its own: of the engine's part,
    `deployment` (its directory and its seed), `providers`,
    `connectors`, `acts`, `projects` (fixed as none: the first start
    seeds no project, and projects are made at runtime), and `clients`'
    `heartbeat_ms`, `link` and `approval` together; of the worker's part,
    `graces` and `programs` (its `check_interval_ms`).
  - **A fixed member is refused** where a document names it, naming its
    path, as an unknown member is, with `What::Fixed`: the application's
    words say where it went. A part left with no member, the worker's
    `programs`, is refused whole; `clients` keeps `provider`, and is
    optional once its other members are fixed: absent, it has no
    provider.
  - **A fixed value is checked as a document's would be,** and joins the
    start's checks across the whole as if read: an owner's provider
    among the fixed providers, an act's connector among the fixed
    connectors, the printed link's loopback check. A fixed value that
    fails one is the application's fault, refused at start by the path
    its member would have, so that a test of the application's
    constants finds it.
  - **In `jig-protocol-config`:** a value `Fixed` given to `engine`
    beside `Defaults`, each member an `Option`, `None` read from the
    document: `deployment`, `providers`, `connectors`, `acts`,
    `projects` (`Some` of none alone), and `clients`, a
    `FixedClients { heartbeat, link, approval }`; beside them
    `reserved`, the application's reserved names
    ([`configuration-engine.md`](configuration-engine.md)). A value
    `FixedWorker` given to `worker`: `graces` and `check_interval`, the
    hub's `source_interval` following `check_interval` as it does when
    read. `Fixed::NONE` and `FixedWorker::NONE` fix nothing; jig's
    reference binary passes them. The typed `Engine` and `Worker` are
    unchanged: a fixed member's field holds the fixed value.
- **The server is the application's.** The clients' listener, its
  certificate and key, and whatever serves a browser are the
  application's service's own members; jig's part keeps what the
  clients' component takes.

## Paths and files

- **A path** is a string of bytes, of one of three kinds, which its
  member fixes: a *configuration path*, a *data path* or a *cache path*,
  after the application's three directories. Configuration is what the
  operator writes and may copy or publish (charters' instructions and
  parts, trusted roots, the agent's configuration); data is what the
  deployment keeps, secrets among it (the deployment's directory, a
  worker's secret, the OpenID provider's key and its clients' secrets);
  cache is what can be fetched again (jig's part names none yet). Every
  trusted roots' file, an LLM endpoint's and a sign-in registration's,
  is a configuration path.
  - *An absolute path,* one beginning with `/`, is taken as written.
  - *A relative path* is joined to its kind's directory when the
    document is parsed, with one `/` between them, without reading the
    disk. It is non-empty, and none of its components is `..`, or the
    start is refused, naming its member; a result past 4,096 bytes is
    refused too.
  - *The directories* are the caller's (`Directories::given`): each
    absolute, given to the parsers with the document by the
    application's startup, which takes them from its arguments. A caller
    that gives none (`Directories::working`), as `jig-test` and tests
    do, has each relative path kept as written, resolved against the
    working directory.
  - *The agent's program and its arguments* are no kind: the worker
    spawns them as written, so a bare program name stays bare.
- **A digest file** (`forms::digest`) holds one SHA-256 digest as 64
  lowercase hexadecimal digits, and nothing else but a final newline.
- **A secret file** (`forms::secret`) holds the secret's bytes as they
  are, and nothing else but a final newline, which is not part of the
  secret.
- **No LLM account's value is in a file** the configuration names: a key
  comes in a request carrying it, and a record from a sign-in.

## Secrets

| Secret | Kind | Configured as |
|---|---|---|
| a worker's secret | shared between the engine and that worker | on the worker, a file holding it, a data path; on the engine, its digest in the worker's setting, in the store |
| an LLM account's record or key | a signed-in source's record (its tokens, the client id the provider issued, the scopes granted, the ID token), or a key | never configured: kept in the store's secrets' records, from a sign-in or from a request carrying it. A registration is public, with no client secret; one naming `secret` is refused as confidential |
| the clients' listener's TLS key; the secrets of the application's sign-in | the application's server's | its own members' files; jig's part names none |
| the OpenID provider's signing key, and each of its confidential clients' secrets | the clients' component's | files `clients.provider` names ([`configuration-engine.md`](configuration-engine.md)) |
| a connector's credentials | the application's | the application's files, or its own secrets' records |
| an application's credential, for runs' workspaces | the application's | its own member's source: a file, or an exchange it refreshes |

- **Read at startup,** each within its bound, from a private file, with
  skein's `read_private_file`: a file readable by anyone but the
  process's user, or reached through a link, refuses the start, naming
  it.
- **Held by the protocol layer,** never the domain: the domains name
  secrets by number.
- **What changes while the engine runs** is kept by its owner, never
  written back to configuration: a rotated refresh token in the secrets'
  store, as skein's accounts driver asks it kept; a minted credential's
  digest in the store's secrets' records.

## First start, and every start

- **A deployment's first start** is the first with an empty store: the
  shell draws the deployment's id and the installation's identifier, a
  `urn:uuid:…` sent to LLM providers as `ext_agent_host_id`, and the
  core seeds owners, the deployment's roles and projects from
  configuration into its first commit. The admitted projects seed as a
  whole; too little capacity for them is refused by the whole check
  after overrides ([`limits.md`](limits.md)), never handled by a partial
  or incremental seed.
- **Every later start** reads the deployment from the store, and the
  installation's identifier, ignoring the one the shell drew. The
  configuration's projects are ignored, every project, seeded or made,
  restored from the store alone. The settings are the defaults with the
  store's changes over them: where the application passes no defaults,
  the document's `rules`, `charters`, `templates`, `policies` and `llm`
  models and providers are them, so a restart with the same document and
  no change behaves as before; a document edited since the last start
  gives new defaults, which a setting no change is over follows,
  recorded as the release's revision, while a stored change stays over
  its member and a reset returns to it. The policies matter only to the
  next project made. Its limits apply as configured, and a narrowing
  reaches every later decision, as a policy's does. LLM accounts are the
  store's, made at runtime; an LLM provider whose source is *none*,
  configured for the first time, gets the deployment's account at that
  start.
- **What the store holds and the configuration does not name** (a
  connector gone, an LLM provider removed) is the domain's to judge at
  restart, as it judges a live set past limits lowered since. A charter
  removed is not among them: it lives in the revisions that hold it while
  tasks use them, and work under it finishes there, while nothing new
  may name it. Nor is a template dropped: no task depends on one.

## Formats an operator writes

- **An address** is one of three objects:
  - `{"socket": "127.0.0.1:7100"}`, a socket address, IPv4 or IPv6;
  - `{"host": "issuer.example", "port": 443}`, a host's name, which the
    shell resolves at startup;
  - `{"in_process": "<name>"}`, an in-process name within skein's bound,
    in one process only.

  The workers' listener and a worker's `engine` take a loopback socket
  address or an in-process name alone, both plaintext; any other is
  refused at its path.
- **A policy's override of a template,** in its `templates` list, is one
  JSON object: `template`, its number; and `executor`, `budget`,
  `deadline` and `priority`, each in the template's form (`priority` a
  number), or `null` where the template's own stands:
  `{"template": 2, "executor": null, "budget": null, "deadline": null,
  "priority": 5}`.
- **A charter's default wake policy,** its optional `wake` member, is one
  JSON object whose members are all required: `words`, `notices` and
  `news`, each a rule, `"never"`, `"immediate"`, `{"batch": {"count": n,
  "age_ms": n}}` or `{"paced": {"span_ms": n}}`, its count, age and span
  above zero; `results`, `"never"`, `"each"` or `"last_or_failure"`; and
  `questions`, `answers` and `timers`, booleans. Left out, the charter's
  default is jig's: every rule `"immediate"`, `results`
  `"last_or_failure"`, the three `true`. A coordinator's: `{"words":
  "immediate", "notices": "immediate", "news": {"paced": {"span_ms":
  1800000}}, "results": "each", "questions": true, "answers": true,
  "timers": true}`.
- **A template** is [`configuration-templates.md`](configuration-templates.md)'s.

## jig's part for a worker

| Member | What it gives |
|---|---|
| engine | the engine's address: a loopback socket address, plaintext, or an in-process name, in one process |
| name, secret | the worker's name, and the file holding its secret, a data path |
| slots | how many runs it hosts at once; its hub's slots follow it unless `hub.slots` is overridden, and one overridden below it is refused |
| graces | the grace after losing the engine, `grace_ms`; the drain's bound, `drain_ms`, how long a worker told to stop lets its runs end their turns before it cancels them, 180,000 when absent; the drain's grace, `drain_grace_ms`, how long a run asked for parts lets the calls in flight at its answer end before its agent cuts them, 10,000 when absent, within the drain's bound and adding nothing to the stop bound; the stop graces of an agent's tree, `agent_stop_ms`; a delivery's deadline, `delivery_ms`; a save's, `save_ms`: with the link's ping interval and silence deadline, what its stop bound is made of, max(ping + silence + grace, drain) + max(agent stop, delivery) + save. The link's silence is at least three pings, or the start is refused at `limits.link.silence_ms` |
| agent | the agent program, which the worker's protocol layer spawns for each run, and which may be the application's own binary run as its `agent` command, smith's agent shell, with its arguments, which the worker passes as written: neither is a path of the document's; and its configuration, a configuration path, smith's agent configuration, which declares endpoint limits for the engine's charter models, by the same endpoint names as the engine's. The worker's routing decodes charters against its endpoints, and its hello states its agent's bounds from it |
| programs | `check_interval_ms`, a positive interval for the host's local login checks. The executable and private source-directory base are the agent configuration's `programs.claude_code.path` and `directory`, supplied with its explicit command environment below the worker root; no directory under a person's home is invented. Without `claude_code`, each source reports failed, no program configured. A model on an endpoint naming `program` takes a program source there, and a credential source on its provider's `direct` endpoint where the provider names one; one on an endpoint without it takes a credential source |
| limits | a profile, and overrides ([`limits.md`](limits.md)) |
| memory_bytes | optional; no worker reads it |

`agent` and `limits` may be absent. An application whose worker takes
its figures from its engine names neither, and refuses them by name.
jig's reference binary requires both, and refuses a worker part without
them, naming the member.

The worker's workspace's configuration is the application's. Workers are
alike: every worker's configuration is the same but for its name and
secret, and every credential its runs need comes with their assignments.
A program's login is not configuration: its holder signs it in on each
host, in the programs directory, and the host's half reports it.
