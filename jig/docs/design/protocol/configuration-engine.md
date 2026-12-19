Contract: jig's part of an engine's configuration document, what each member gives and the checks a start makes of it; every application's engine startup and the documents its operators write depend on it.

# Configuration: jig's part for an engine

How the document is read, its paths, files and secrets, and the members an
application may fix are [`configuration.md`](configuration.md); every
member's name, type, bound and whether it is required is in
`jig/crates/jig-protocol-config/src/members.rs`. The templates are
[`configuration-templates.md`](configuration-templates.md), the limits
[`limits.md`](limits.md).

## The members

| Member | What it gives | Used by |
|---|---|---|
| deployment | the deployment's directory, a data path, which holds the store, transcripts and the secrets' store; the seed's source, for tests. Retention's horizons are engine limits, overridden by name | the store; the shell |
| owners | the deployment's first owners, each a provider and a subject, each an owner of every project seeded with it and of the deployment's roles | the people child, on a first start |
| providers | the numbers and kinds that identities name, and nothing else: jig runs no provider's exchange. Of kind *link*, the printed link's; of kind *deployment*, exactly one, the deployment's own, for services' credentials; of kind *application*, each of the application's ways of signing in, whose identities its server verifies on its own routes and asks the clients' component to mint a credential for. The settings and secrets of the application's sign-in are its own members | the people child; `jig-protocol-engine-clients`, which mints a printed link's credential for the first owner it names, a service's under the deployment's provider, and a `Mint`'s only for an identity whose provider is of kind application |
| rules | the deployment's rules, as the default of that setting when the application passes none: the ceilings every project's policy is under. A ceiling, the rules' or a project policy's, names in `models` the configured models it allows, from the llm member's, or every one without it; a role's authority names its models the same way: they seed the role on a first start, and the store keeps them by name | authority |
| projects | each project seeded on a first start: its number, from 1, since 0 is the deployment's roles' and refused here (`What::Bound` at the number); its name, which may be left out for "project-N", N its number, the seed's names unique, in shape and none the application reserves, or the start refused at `projects[i].name`; its policy, either inline, with its spend per period, its roles (each one's authority, the spend a party in it may allot per period, the kinds of proposal it decides) and its overrides of templates' defaults, or as `policy: N`, the number of a policy among the settings, which the seed copies from the current settings as `MakeProject` copies one, so that an application's stock policy reaches its seeded projects with no copy of its own; its parties' roles. Its resources and homes come by adoption (below) | the core, on a first start |
| policies | each policy a project made after the first start starts from, as defaults when the application passes none, with the store's changes over them: numbered from 1 and never renumbered, as templates are; each a whole policy in a seed's format: its ceiling, its spend per period, its roles, its escalation role, its requirements, its projections' authority, its permissions' roles for adoption and its overrides of templates' defaults. Checked at every start as a seed's policy is: within the rules, its roles well formed, its overrides' templates configured, and its owner role able to be a root's requester; one that fails refuses the start, at its path. A project made from one keeps a copy, which no later change or removal here reaches. With none, no project is made after the first start | the core, at each `MakeProject` |
| charters | each charter the deployment offers, as defaults when the application passes none, with the store's changes over them, numbered, and optionally named: its instructions (a file it names, a configuration path), its documents (each a resource's name, a path and an optional heading, `{"connector": n, "name": [s, ...], "path": s, "heading": s}`, and none when the member is absent), its models, named from the catalogue's (its main model, and those its sub-agents may use), and `rest`, whether every other model of the catalogue follows them, its sub-agents and its later (`subagents` and `later`, below), smith's tool families its runs are offered (`inspect`, `modify`, `shell`, `agents`), and every host family, which a task's authority narrows, the format carrying no mask of them; the hosts that may run it (`hosts`: `workers`, `engine` or `both`), its waiting time, a call's timeout (`call_timeout_ms`), its default wake policy (`wake`, [`configuration.md`](configuration.md)), which a task made under it takes when its batch entry names none, a template's task among them, whether its runs resume, its parts (`parts`, below; none when the member is absent), its default budget (`turns`, `spend` and `time_ms`, and a reserve of turns and time), which applies to a task whose batch gives none. Its models are those it allows, in order; a task that names none takes, at each run, the first of its run's phase's order whose LLM provider has a usable account serving its payer. It names no account: the core chooses one with each run's check | the core; `jig-protocol-charter` |
| templates | each template the application defines, as defaults when the application passes none, with the store's changes over them, numbered and never renumbered, with its defaults; jig's chat and goal among them unless the application drops them ([`configuration-templates.md`](configuration-templates.md)) | the core, only to serve each project's merged templates in `me`; the client, which fills them in |
| hosts | the workers' listener, `listener`: its addresses, each a loopback socket address or an in-process name, plaintext; a listener on an in-process name tells the core its workers are in its process, and that no worker outlives it. No worker: `workers`, naming them, is refused, "workers are settings in the store". `fleet.configured_workers` and `fleet.worker_name_bytes` fit within the link's `link.names` and `link.name`, or the start is refused at the link's limit | the fleet; `jig-protocol-engine-workers` |
| llm | the LLM providers, each numbered, with its name for showing and the `endpoint` its added models take, and, where that endpoint names a program, an optional `direct` endpoint, naming none, that its sign-ins and keys take (below); its endpoints, each with an optional `program` named among its provider's `programs`; where the application passes no defaults, the models, each a default of the `model` setting, numbered by position from 1, and each provider's `models`, naming them, both refused where it passes them: each model's window, output, the efforts it takes, low to high, or none (`efforts`), and the one of them a task given no LLM choice takes (`effort`, the first when left out), its name for showing (`shown`, optional), whether a picker shows it (`picker`, true when left out), and the rest of what smith's agent configuration declares of it, its prices (input, cached input, output, and cache writes when priced apart, in its price `unit`), the faster speeds it is served at, at most four, each its name, its four prices in the model's price unit and at most two other names its provider may report it served under (`speeds`, each `{"name": s, "also": [s, ...], "prices": {"input": n, "cached": n, "output": n, "cache_write": n}}`, `also` and `cache_write` optional; none when left out), and the one of them a run takes where nothing chooses another (`speed`, optional; the provider's standard speed when left out), its prompt cache's life in milliseconds (`cache_life_ms`, optional, 0 or left out for a model with no prompt cache) and its optional `description`, what it is good at, for the brief's catalogue; the sources it offers: a sign-in, with its public registration (its entry client id, its name hint, its authorization, token, revocation and published keys' addresses with their transport, its issuer, its scopes and those that must be granted, its resource, its redirect's path, and its port where fixed, an ephemeral loopback port for each sign-in otherwise), keys, programs, a program named `claude_code` where the program is Claude Code, or none; a sign-in waits for its redirect within the profile's sign-in deadline, a limit of the driver ([`limits.md`](limits.md)); and the facts its terms ask an application to show: whether a signed-in source is a plan, and its manage-usage address. No account, key or record: accounts are made at runtime and kept in the store. Its providers, each with the endpoints that name it, are the defaults of the `provider` setting and the providers a start runs, where the application passes no providers' defaults; one that passes them has the member refused | the core; smith's and skein's components and skein's accounts driver, through the application's startup; `jig-protocol-accounts` |
| clients | the heartbeat of the clients' streams (`heartbeat_ms`); whether the clients' component gives a printed link's one-time secret at start (`link`), whose URL the application's startup prints, only where its clients reach it on loopback, which that startup checks against its own listener; `approval`, a boolean, false when absent, whether it holds sign-ins approved by a signed-in browser, apart from `link` and only where the listener is on loopback too, which the startup checks the same way; `provider`, the OpenID provider's, or `null` or absent for none: `key`, the file of its signing key, a data path, an RSA key of 3072 bits as PKCS#8 PEM (`-----BEGIN PRIVATE KEY-----`), made on the host that uses it by the application's setup (`openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:3072`), mode 0600 and owned by the service's own user, never copied, printed or logged; the start refuses, each with its reason, a key of another form or size, a file readable or writable by group or others, reached through a link, or owned by another than the process's effective user; a key replaced is a file replaced, made anew on its host, which its key set's `kid` names anew; `clients`, each its `id` (1 to 255 visible ASCII bytes, unique), the file of its `secret`, a data path, or `null` for a public client, and its one `redirect_uri` (`https`, or `http` on loopback with a port), none to 256, the issuer's bound, an application adding its own while it runs; and `addresses`, the providers, each of kind application or link, whose subjects are verified addresses, given as the claims' `email`, a link's being the deployment's own word on its one owner. A key skein's issuer refuses, a client off its rules, or a provider in `addresses` of another kind refuses the start at its path. The provider's codes and access tokens are counted by the limits `provider_codes` and `provider_tokens`. The listener, its certificate and key, and what serves a browser are the application's service's own members | `jig-protocol-engine-clients` |
| connectors | the application's connectors' numbers, as the core knows them; none takes the number the core keeps for its own procedures (below), and none twice | the core |
| acts | the deployment's acts each connector may make in its owners' name, none without the member: a list of `{"connector", "may"}`, each `connector` one of `connectors`, at most once, and `may` the kinds it is granted, each at most once, among `close`, `add_key`, `remove_account`, `adopt`, `make_project`, `remove_project`, `make_standing` and `amend_standing`. A connector not configured, or named twice, and a kind unknown, or named twice, refuse the start at their path. The validated entry count becomes people's `act_grants` memory bound, checked by its constructor; each entry charges at most one of every act kind. Every act is refused while `owners` names none | the people child, at every start |
| agent_kind_marks | optional object of up to 256 names, each in the charter-name form and unique, mapped to integers 1 to 5; `job` is reserved. Omission uses the application's stock map, if any | the core, at start, for project summaries |
| limits | optional: a profile, and any limit overridden by name ([`limits.md`](limits.md)); absent, the application's base. An application whose limits are settings refuses it | every child and component of jig's |
| memory_bytes | optional: the application's byte budget, handed to it unchecked | the application |

## LLM providers

The LLM provider's `name` is nonempty UTF-8 without control characters,
at most 256 bytes. Bidi controls U+061C, U+200E–200F, U+202A–202E,
U+2066–2069 and invisible formatting U+00AD, U+180E, U+200B–200D,
U+2060–2065, U+206A–206F, U+FEFF, U+FFF9–FFFB are refused.
`signed_in_plan` is a required boolean for an offered sign-in. Without a
sign-in it may be absent or false; true requires an offered sign-in.
`manage_usage`, when present, is a whole public HTTPS address, at most
2,048 ASCII bytes, with a nonempty authority and no user information,
query, fragment, whitespace or markup. The address check is syntactic:
private and loopback hosts are accepted; uppercase `HTTPS://` is refused.
A signed-in plan or an offered program requires that address. Other
providers may omit it. These are public facts, independent of a sign-in's
registration. A program source remains a plan even when `signed_in_plan`
is false; account classification is recomputed from its remaining sources
on removal and from current configuration on restore. No separate plan
display name is configured.

A provider's `keep` and `drop` say which names of its list are models for
this work. A name is kept when a `keep` pattern matches it and no `drop`
pattern does. Each is a list of at most 16 patterns of 1 to 64 bytes of a
model name's own bytes, `*` standing for any run of them, `?` for exactly
one, matched against the whole name. `drop` is optional and absent is
none. A provider with no `keep` has no list, and none is read; with
`keep`, `endpoint` is required, since a read goes there, or to its
`direct` endpoint where it names one. A bad pattern, or one past its
bound, refuses the start at its path: `llm.providers[i].keep[j]`.

A provider's `direct` is the second way to its models, for a provider
whose `endpoint` names a program and that offers a sign-in or a key: its
program sources reach its models through the program on `endpoint`, and
its sign-ins, keys and *none* reach the same models directly on
`direct`. It names one of `endpoints` that names no program and speaks
`endpoint`'s dialect, so that each of the provider's models is the same
model either way; it may share `endpoint`'s address. The start is refused
at `llm.providers[i].direct` where it names no endpoint, one naming a
program or one of another dialect, or where the provider's `endpoint`
names no program or the provider offers neither a sign-in nor a key. A
model keeps its `endpoint`, the program's; the endpoint a run takes is
its source's, and a list is read on `direct`. A provider with one way,
as OpenAI, names no `direct`.

Every model of the catalogue belongs to exactly one numbered LLM
provider, including providers whose source is none (`Model.provider`).
Where the application passes defaults, `endpoint` is required of each
provider. Omitted or empty providers therefore require an empty model
catalogue. Endpoint backend names do not select accounts or infer
provider membership. The public JSON refuses `llm.accounts` and an
endpoint's `account` member at their paths.

## Charters

**A charter's models.** `models` names the models it allows, in order,
the first its main; `rest` is false when left out, and with no `models`
member the charter takes them all. A document of the earlier form names
no `models` but its main `model`, the first configured model when left
out, and `alternatives`, its other models, each once; `rest` is then true
when left out. Beside `models`, `model` and `alternatives` are read and
ignored.

**A charter's parts** are a list, in order, each
`{"on": [s, ...], "instructions": s}`: `on` the reasons it is for, each
`first` or a kind that chooses parts, named as jig's store names it, at
most once; `instructions` a file it names, a configuration path, read as
the charter's own instructions are, whose text a run its reasons meet
reads after the charter's. The start is refused at the path of what
fails: a name that is no kind, an always-offered kind or a name given
twice (`charters[i].parts[j].on[k]`); an empty `on`
(`charters[i].parts[j].on`); and a part past `tasks.charter_parts`
(`charters[i].parts[j]`). A charter whose runs resume may hold parts. The
charter's stored policy, its parts with it, stays within `core.run_bytes`
([`limits.md`](limits.md)), as its instructions do alone.

**A charter's sub-agents and later** are optional, each absent for none,
so that a document of the build before reads the same: `"subagents": [s,
...]`, the models its runs' sub-agents may use, each a model's name as
`models` names one; and `"later": {"models": [s, ...], "subagents": [s,
...]}`, the order of every run after a task's first activation's,
`models` required and its first the main, `rest` following it as it
follows `models`, and its own sub-agents, `subagents` absent for none.
Like `models`, they name models alone, at each model's default effort and
speed. The start is refused at the path of what fails: a name no model
has, or one given twice in one list (`charters[i].subagents[j]`,
`charters[i].later.models[j]`, `charters[i].later.subagents[j]`); and a
`later` with no `models`, or an empty one (`charters[i].later.models`).
Each list is bounded as `models` is, and the settings' check holds each
within `settings.alternatives`.

## Delegation, connectors and credentials

- **A delegation's kinds,** in an authority the rules, a policy or a role
  gives: a list of `{"kind", "number"}`, at most `authority.executors`,
  `kind` one of `charter`, `procedure`, `role` and `job`. A charter's
  number names one of `charters` and a role's one of its policy's roles,
  or the start is refused at the number; a procedure's number is its
  connector's and a job's its application's kind, neither checked here,
  since the core refuses a batch naming a job of a kind the application
  does not declare. Any other `kind` refuses the start at its path.
- **Each connector's own configuration** (its system's address, its
  credentials' files, the address of its webhooks' listener, its
  procedures' settings and texts) is the application's, in its own
  member.
- **An application's credentials** for its runs' workspaces (a token to
  fetch and push) are its own members: each with its number, as the
  domain names it, and its source, a file or an exchange it refreshes.
  jig's part names none; the accounts child hears each generation from
  the application's root.
- **The application's own children** take their configuration from the
  application's members, as its root gives them.
- **Resources and homes come by adoption,** after the first start, by an
  owner's request: a resource is a project's once its connector has read
  what the application may do there, which configuration cannot say. A
  home is a resource its adoption names as the project's home for that
  connector. A project seeded with none has none until then.

A copied seed is checked against the effective rules and authority
limits, its references, and the byte price of its complete policy
snapshot before any store opens. A refusal at the policy's delegation
names its executor count and `authority.executors` limit; a snapshot
refusal names its bytes and `core.policy_bytes` limit. Unknown references
name their member.

## What the core takes that no member names

- *a project's current period and its budget,* from the application's
  root as each period begins, the first at the deployment's first start,
  before the core admits a party's request; the store keeps the current
  one across restarts, and the policy's spend per period bounds its
  budget;
- *a party's pool* for a period: the allotment their role gives, from the
  project's policy;
- *a task's authority and budget, as a template gives them:* in the
  request, never in configuration the core reads. The client fills a
  template's authority (the creator's role narrowed) and its budget into
  a `Create`, and the core checks them as it checks any request, a budget
  given as `AsAllowed` resolved at admission;
- *the core's recurring procedure:* the core's own, under a number the
  core keeps for its procedures, which no connector takes;
- *the engine's tool families' bits* in an authority: jig's own
  numbering, the same in every deployment;
- *a brief's budgets,* `core.brief_core_budgets`, limits by name: a fresh
  brief's transcript text (`tail`), a standing task's Now (`now`), a
  brief's What you hold (`holdings`) and the rest;
- *a resumed conversation's bytes and the hub's turns:* limits, from the
  profile;
- *the application's reserved names:* words, fixed in its binary
  (`Fixed`'s `reserved`), that no project's name may be as names
  compare; none where it gives none, as jig's own clients do. A seed's
  name, configured or given, that is one refuses the start at
  `projects[i].name`, as one out of shape does.
