# The configuration and `temper-box init`

**Since 2026-11-16 the document holds no `application.machine`**
(`../configuration/moved.md`): an owned or fake forge's place is chosen
when it is set up and kept in its setup file, and a test's fake GitHub
is `application.test.github` (`place.md`). Where this document gives
`application.machine`, its parts or the ports `temper-box init --box`
chooses for them, read the setup file's members, chosen at set-up;
`temper-box init --box` writes no `machine`, still makes `demo/bin/git`
and `provider.key`, and writes `engine.clients.provider` with no client
(`place.md`, 6).

**Since 2026-11-17 the document holds no `engine.llm` and no
`application.demo`** (`../configuration/providers.md`): the LLM
providers are settings, the stock's OpenAI and Anthropic their defaults,
and the playground's scripted provider is the box's constant, its port
chosen at the box's start, its key made at the playground's start and
its scripts in the binary. Where this document gives either member, the
scripted model's port or `demo/llm.key` as `temper-box init` writes
them, read `../configuration/providers.md`: `temper-box init` writes
neither member, no `demo/llm.key` and chooses no scripted model's port,
and `--box` still makes `demo/` and `demo/bin/git`.

## 1. The deployment document and its machine settings

- **One document,** `temper-box serve`'s, `temper.json` in the
  configuration directory (../configuration/README.md, section 2 and ../configuration/directories.md). Every
  `temper-box forge` command and `temper box` read it whole, check it
  as ../configuration/startup.md, section 1 says, `application.machine` among it,
  and act on their part: they read no file but their own part's.
- **It names no forge.** A forge is a record of the forge connector,
  made by the act that sets it up or connects it, and numbered next when
  it is made (../forge/engine.md, 1 and 2): its kind, mode, place, git
  program, bot and first repository's intent are its record's, carried
  by the act that makes it, `SetUp` for an owned Forgejo (`owned.md`, 5, `owned-repositories.md`, 1),
  `Connect` for a Forgejo elsewhere (`reconcile.md`, 5) or GitHub (`github.md`), and
  `StartPlayground` for the playground's fake one (`playground.md`). A first run's
  document names none (6).
- **The document keeps the machine's:** the clients' and the webhooks'
  listeners; in `application.machine` (../configuration/engine.md),
  what the forges a box can run take from this machine, the box's owned
  Forgejo's port and the fakes' ports among it, which `temper-box init --box`
  chooses and the box holds from its start (`box.md`, 1, `init.md`, 5); and the limits,
  whose forge members count the deployment's forges and repositories,
  never a sum over its forges (../forge/README.md, section 6).
- **`application.machine`,** each of its parts absent, or null, for
  none:

  ```
  "machine": {
    "owned": {
      "forgejo": "/opt/forgejo/forgejo",
      "runner": {"binary": "/opt/forgejo/forgejo-runner",
                 "labels": ["temper-host:host"], "capacity": 1,
                 "path": "/usr/local/bin:/usr/bin:/bin"},
      "listen": {"socket": "127.0.0.1:3000"},
      "remote": "http://127.0.0.1:3000",
      "person": {"login": "ada", "email": "ada@example.invalid"}},
    "fake": {
      "listen": {"socket": "127.0.0.1:8369"},
      "remote": "http://127.0.0.1:8369",
      "git": "demo/bin/git"},
    "github": null}
  ```

  | Member | Type | Bounds |
  |---|---|---|
  | `owned` | the box's owned Forgejo | its members below; the owned kind's group (`box.md`, 1) and the offer to set one up (`owned.md`, 5) need it |
  | `owned.forgejo`, `owned.runner.binary` | cache paths (../configuration/directories.md), or `"fetched"` | checked against the pins of `owned.md`, 1; `"fetched"` names temper's pinned build in the cache, which `temper-box forge fetch` writes (`owned.md`, 6) |
  | `owned.mirror` | absent, or `{"forgejo", "runner"}`, each an origin | each `https://HOST` or `https://HOST:PORT`, no path: where `temper-box forge fetch` asks for the pinned paths (`owned.md`, 6) |
  | `owned.public` | absent, or an origin | `https://HOST` or `https://HOST:PORT`, no path: the address people reach this Forgejo at, behind a proxy; written as `ROOT_URL` and `DOMAIN` (`owned.md`, 2); refused beside a set `owned.sign_in`, at that member's path (`../openid-provider.md`, 9) |
  | `owned.runner` | the runner's members, or null for none | `capacity` at least 1; `labels` at least one, at most 8 |
  | `owned.listen` | an address, jig's format | a socket address on loopback; unique among the deployment's listeners and the machine's ports |
  | `owned.remote` | an HTTP base | `http://<listen>`: the forge's git base |
  | `owned.person` | `{"login", "email"}` | a Forgejo login other than the bot's and `temper-admin`, and with `sign_in` set other than `work` too, its address not the bot's (`../openid-provider.md`, 9) |
  | `owned.sign_in` | a client of `engine.clients.provider`, or `null`; absent as `null` | the client a box's owned Forgejo signs in through (`../openid-provider.md`, 9) |
  | `fake` | the playground's fake forge | its members below; the fake kind's group (`box.md`, 1) and the playground's start (`playground.md`) need it, and `application.demo` beside it |
  | `fake.listen` | an address, jig's format | as `owned.listen` |
  | `fake.remote` | an HTTP base | `http://<listen>` |
  | `fake.git` | a data path | the playground's git, a link to `temper-box fake git` (`init.md`, 5, `playground.md`): the program the engine names in each of the fake forge's repositories' records, for the worker to spawn in place of `workers[].git` (../channel.md, section 4) |
  | `github` | GitHub's place, `{"api", "transport", "remote", "web", "git"}`, or null | null for github.com's (`github.md`, 1); a place only to point at a fake (`box-backends.md`, 1) |

- **Runner slots:** change CI and tiers whose workflows use `temper-host`
  share the owned runner's capacity, including other repositories' jobs.
  `application.machine.owned.runner.capacity` has minimum and default 1
  (6). To run CI beside one single-job tier takes 2 slots; beside two
  such tiers takes 3. Multi-job workflows need a slot for each concurrent
  job. With only one slot a slow tier can keep CI waiting and prevent
  landings during its run. A capacity edit reaches an existing runner
  through re-preparation (`owned.md`, 3); stop the box, edit `CONFIG/temper.json`,
  then restart on the same configuration, data and cache directories.

## 2. Forge setup entries and records

- **A forge's setup entry,** what the setup host and the box's commands
  set an owned, fake or managed forge up with, is made from its record
  and, for an owned or fake forge, the machine's part of its kind: its
  bot, the record's, `temper` for an owned or fake one; an owned or fake
  forge's directory, `forge-N` or `playground-N` (`README.md`, section 3); an owned forge's binaries,
  runner, port, person and origins, `owned`'s; a fake forge's port and
  git, `fake`'s, its seed's owner `playground` and its one repository
  `widget`, landing on `main` (`playground.md`). A managed forge's is its record's
  alone: its records are made when the person connects as its admin
  (`reconcile.md`, 5), and its admin token's name is `admin`, not the owned forge's
  `temper-admin`. No entry names an org: an owned forge's org is its
  first repository's, made by `Create` (`owned-repositories.md`, 1).
- **A Forgejo connected** with its bot's tokens has no setup entry
  (`README.md`, section 4); GitHub takes none (`github.md`).
- **The page's actions are the engine domain's offers**
  (`../../domain/forge/adoption-connection.md`, 1): "Set up a Forgejo here" while the
  machine names the box's owned Forgejo and none is kept (`owned.md`, 5), and
  "Connect as its admin", which makes a Forgejo elsewhere from the
  address the person gives (`reconcile.md`, 5). The client cannot infer these offers
  from the configuration.
- **The owned card's configuration** gives its data directory, Forgejo's
  and its runner's versions and the person CI jobs run as; the card says
  CI is unisolated and Forgejo stops with `temper box` (`owned.md`, 5;
  `../../client/forge/deployment.md`). After connect it offers "New repository",
  with the set up's organization and repository fields (`README.md`, section 9
  ), including after a restart. The card
  names the `person_password` path, never its value.
- **GitHub's connected card** shows the setup URL to set on GitHub
  (`github.md`, 3); before any accepted installation, the action is "Install the
  App", and after one, "Install on another account" (`github.md`, 4).
- **A forge's record names no credential:** its secret records hold
  them (`README.md`, section 3). An owned or fake forge's place is the machine's
  part's, written out, never derived: its `api` the port's address,
  plaintext, and its `git` the `remote`, `http://<listen>`, which a fake
  forge does not serve yet (`playground.md`).
- **A forge's number is its stable id** (../forge/engine.md, 1), given when it
  is made and never reused, even once the forge is removed: its secret
  records are kept under it; and records made for another kind or
  address leave a forge not connected, named, with nothing erased
  (`README.md`, section 3).

## 3. Listeners and startup checks

- **`webhooks`,** `application.webhooks`, `{"listener": address}`, on
  loopback; each Forgejo forge's secret is its `WebhookSecret` record
  (../configuration/engine.md; skein's `forge/README.md`, section 6).
- **The clients' listener at a fixed address,** for GitHub: GitHub's
  redirect and setup URLs name it, so its port is never 0 (`github.md`, 1).
- **`temper-box serve` checks `application.machine`,** and reads one file
  of a forge's setup, an owned or fake forge's handover (`README.md`, section 3).
  Under the box, as `temper-box internal serve --box`, it adopts the box's
  pipe, over which it asks for a forge's group, and for its removal
  (`box.md`, 1).
- **`application.demo`,** the scripted model's fake LLM, `llm` alone,
  or null for none (`playground.md`).
- **`application.welcome`,** `true` to show the welcome; absent, none
  (../configuration/engine.md).
- **An owned example** ships for a person, a test or QA's host to start
  from (4).
- **`temper-box init`** writes a deployment that starts (5), with the
  default document (6).

## 4. The owned example

The box document written by `temper-box init --box` and the owned example take
jig's `standard`'s `documents.lines`, sixteen entries for each creating
executor list, and its `tasks.charters`, twelve.
This holds the reference's eligible charters 1, 2, 4, 5, 6 and 7 and its
configured procedures without shortening either offer. The deployment's
effective limits must still fit its codecs.

`docs/examples/owned/` is a configuration directory (../configuration/directories.md
). Its document, `temper.json`, is a whole one, `engine`,
`workers` and `application`, for the box's owned Forgejo with a runner,
webhooks, one worker and two LLM providers, with no
LLM account: a person adds one from the client once the deployment has
started (../credentials-llm-accounts.md, section 1). Beside it are the files it names
that hold no secret: the charters, `charters/`, short texts a person
edits. The worker's secret is a data path and never shipped: the walk
`box` (`temper help box`) says how it is made in the data directory. A person, a test or
QA's host starts from a copy and `temper box --config COPY` runs it
(`box.md`). The agent's configuration is temper's to write
(`../configuration/figures.md`, section 6).

- **Its owned Forgejo,** the machine's `owned` (above), with a runner
  whose label is `temper-host:host`, at `127.0.0.1:3000`, and the person
  `ada`, whose org is `acme`; the document names no forge. The person
  sets it up from the client under the box (`owned.md`, 5): its `SetUp` makes
  forge 1, the first forge made, in
  `forge-1`, its bot `temper`, its place the machine's, `api` and `git`
  from `listen`, plaintext; no credential, since its records are made
  at `started`, from the handover (`owned.md`, 5).
- **Its landing rule** covers `acme/widget`'s `main`, and asks for CI,
  Actions on the owned runner, the head up to date with its base, and an
  agent's review, gate 1, at a clean head (../configuration/engine.md).
  `acme/widget` is a repository the person makes in the org on
  Forgejo's web, with Actions, then adopts (`owned.md`, 5).
- **Its owner may do the forge's work in the org,** and no more: the
  rules' ceiling, the project's ceiling, its role's authority and its
  projections each hold one grant on the org, `acme`, for each kind a
  change and its goal's issue use (`../../domain/forge/effects.md`, section 1):
  read, push, open a pull request, merge, comment, create an issue, edit
  a pull request, update it from its base, close or reopen it, and edit,
  close or reopen an issue; 10, as the process tier's owner holds them.
- **Its LLM providers** (../configuration/README.md, section 2), written out
  whole: 1, OpenAI, its public Responses endpoint and gpt-6.1-sol, the
  first and so the charters' default, then gpt-6-luna, the cheapest,
  each with its window, output and prices, offering keys and ChatGPT's
  sign-in.
  The sign-in is a plan's (`signed_in_plan`, its manage-usage address
  `https://chatgpt.com/settings/usage`), on ChatGPT's public
  registration as jig's live sign-in uses it (jig's
  `domain/providers.md`, 2.2): the issuer `https://auth.openai.com`,
  the entry client `dynamic_agent_client`, the name hint `temper`,
  authorization at `/api/accounts/authorize`, the token at
  `/api/accounts/oauth/token`, revocation at
  `/api/accounts/oauth/revoke` and the published keys at
  `/.well-known/jwks.json`, all on `auth.openai.com` over TLS; the
  scopes `openid profile email offline_access resource.invoke
  chatgpt.tokens.use.direct`, the last of which must be granted; the
  resource `https://api.openai.com/v1`; the redirect
  `127.0.0.1:1455/auth/callback`, its port fixed, as the registration
  requires. A plan's runs use the same endpoint and model as a key's,
  with the grant as a bearer (jig's `protocol/llm.md`, 5.3). The charters
  allow the provider's models in order, the default the first whose LLM
  provider has a usable account (../llm.md, section 5; jig's
  `domain/tasks/README.md`, section 3).
- **Its agents' figures** are the `agents` setting's default
  (`../configuration/figures.md`, section 5), and temper writes the
  agent's configuration from them, OpenAI's endpoint among its
  endpoints, and Claude Code's program as the worker finds it
  (`../configuration/figures.md`, section 6). They're `temper-box init`'s figures, sized
  for a project of fabrig's scale (../configuration/stock.md): smith's
  `standard`, with `declared` `memory` 2,147,483,648, `tool_payload`
  the largest smith admits at its endpoints' and models' output of 128,000
  tokens (106,464 bytes; ../configuration/derived.md, 3), `read_window` 256,
  `conversations` 26 (room for a run and 25 sub-agents, smith's
  `protocol/limits.md`, 2.2: a run's main conversation and its
  sub-agents', each a program session of its own on Claude Code, smith's
  `protocol/programs-claude-code.md`, 1.10) and `calls_per_response` 48 (smith's
  `domain/session.md`, 5, and smith's `protocol/limits.md`, 2.3), and `policy`
  `max_turns` 800, `check_timeout` 60,000 ms, `group_stop` 10, `inbox` 82
  (a run's inbox, jig's `standard` `tasks.run_inbox`, which the fleet
  holds the agent to at its hello) and `unacknowledged` 8. The stock's
  charters run up to 800 turns;
  each permits modifying work with a 60,000 ms reserve, so the agent's
  check timeout must fit that reserve. smith's two-byte rendered
  separator makes the agent's advertised message bytes its payload less
  two, and the engine's message and result bounds are those
  (../configuration/stock.md). Its largest call is then its payload, the
  larger of that and its outcome (../configuration/limits.md,
  `standard` against the agent). smith's standard sizes with nothing
  declared refuse the example's model declaration at start.
  `temper-box init`'s agent takes the same figures but its endpoints and
  programs (5); its scripted model's window is `gpt-6-luna`'s, so its
  room is the same (6).
- **Its `engine.limits`** are jig's `standard` profile (../configuration/stock.md
  ) with the overrides ../configuration/limits.md asks so that the
  engine's documents fit temper's client, those its agent sets, and the
  machine's concurrency the box keeps, and no other:
  - `documents.rows` 2, temper's client's rows, and
    `documents.text_bytes` 512, the most document text its web and
    terminal clients receive: their wire takes the larger of their
    `text`, 512, and a hold's account, 512 (jig's
    `client/domain/contract/documents.md`, 3), and refuses a longer one. It is
    also the piece a client reads a task's text in (jig's
    `client/domain/contract/reads.md`, 1), so it is as large as they take. A
    run's `read_task` has its own room, the agent's `tool_payload`, 106,464
    (`../../domain/routing.md`, 2);
  - `tasks.message_bytes` and `tasks.result_bytes`, the agent's
    advertised message bytes (above): the fleet holds the agent to the
    engine's message bound at its hello (jig's
    `protocol/limits.md`), and a result is a message in its
    parent's inbox; and `tasks.inbox_bytes`, `tasks.inbox_messages` at
    that bound, 874,120, so that a task's row stays within the journal's
    carrier (`root.journal.transcript_bytes`, below);
  - the machine's concurrency where `standard` sets another than the box
    had, the fleet's workers and the clients' streams and their carriers
    (../configuration/stock.md), each at what the box had. `standard`'s
    `fleet.slots`, 4, holds the worker's `slots` with no override.
  `standard` holds the owner's grants (16), their names' segments (8),
  the notes' scopes past them, the watch room and the reference's
  charters and executors, so none of small's overrides for them stays.
- **Its worker's `limits`** are jig's `standard` profile with those of
  the hub's that it, sized for any agent, sets past smith's agent
  (../configuration/limits.md, the worker's check against the agent),
  and no other: `hub.accounts` 4, the agent's accounts; `hub.run_calls`
  48, the agent's calls; and `hub.event_bytes`, the agent's advertised
  message bytes. `standard`'s `hub.slots`, 4, holds its `slots`, 4, so
  that two chats and a goal's agents run side by side
  (../configuration/stock.md).
- **Its `application.limits`** are temper's `standard` with
  `checkout.workspaces` and `git_component.operations` 4, the least the
  worker's slots take (`../../domain/worker/agent-processes.md`, section 1);
  `checkout.message_bytes` the agent's payload, so the checkout accepts
  the agent's largest call; `forge.client.op_bytes` the engine's result
  bound, which the root holds it to, and `forge_component.body_bytes`
  21,341, which holds that write and its marker; `forge.judge_projects`
  8, jig's `authority.projects` in `standard`; the forge's repositories
  and output (6); and the turn's bounds below.
- **Its turn's bounds derive from smith's largest turn,** T, the
  agent's `turn_body`, which its configuration derives (../configuration/limits.md
  , the turn's check). The model's reasoning allowance,
  `reasoning_item`, is 65,536 bytes: a plan's model's reasoning items
  stay within it in ordinary use, so a chat on a plan is not held for
  its reasoning, and a person may lower it, with these bounds
  (../configuration/worker.md, section 2). Each bound is the least the turn's
  check takes, past jig's `standard` profile's:
  - both hubs, `engine.limits` and the worker's `limits`:
    `hub.turn_bytes` T; `hub.transcript_bytes`
    W + (B − 4) × ⌊W / 4⌋, where W is `core.resume_bytes` and B is
    `size_of::<Box<[u8]>>()`: the window and a box for each turn it can hold;
    `hub.turn_queue_bytes` 8T, the agent's eight unacknowledged turns
    (the worker's check, above);
  - the worker's `limits`: `io.output` a turn of T's frame on its link,
    header included, past the profile's 1,048,576, so that the worker's
    link is made (jig's `protocol/channel/liveness.md`, 1, and `protocol/channel/README.md`, 10);
  - `engine.limits`: `core.resume_bytes` T + 4, one largest turn with
    its length, so that a chat's window resumes whole up to that size;
  - `application.limits`: `root.journal.transcript_bytes` T + 4, the
    resume setting's bound; `root.loads.transcript_bytes` T;
    `root.loads.bytes` and `root.loads.reply_bytes` T and a row's slot;
    `root.loads.read_bytes` 2T, the turn and room as large again for
    the evidence a read carries with it (../configuration/README.md, section 9).

  A test holds the example's and `temper-box init`'s figures to this
  derivation from their agent, and its writer rewrites them:

  ```sh
  SKEIN_CODEGEN_WRITE=1 cargo nextest run --locked -p temper --test suite -E 'test(startup::turn_bounds)'
  ```

  jig's `standard` store page admits the frame of any turn smith admits,
  up to 33,554,432 bytes, and the store's frame and the worker wire
  carry it (../configuration/settings-output.md, 1; jig's `protocol/store/transcripts.md`, 1).
  The other KV bounds stay as they are: a turn's body is a transcript
  file's, never a KV value. Startup refuses a figure past its wire
  field's ceiling.
- **Its `memory_bytes`** are deployment budgets, never declarations of
  a service's worst case. `engine.memory_bytes` meters the engine's
  held bytes (`../../domain/root.md`, 4.1); no start compares memory with
  a sum or names a deficit (skein/docs/foundation/programming-model.md, 6.3).
  - The forge's API token is within `standard`'s, as `small`'s,
    `forge_component.token_bytes`, 512, past which the start is
    refused; an owned forge's longest `git` base is `http://` with a
    loopback address and a port, `http://127.255.255.254:65535`,
    28 bytes.
  - The worker's agent's `program` and the configuration's path among
    its `arguments` fit Linux's `PATH_MAX`, 4,096 bytes; Claude Code's
    path and programs directory, which the host's half holds to check
    a program's login (smith's `protocol/programs.md`, section 4),
    fit the same bound.
  - Its other addresses and secrets, logins, emails, binaries and
    charters, and LLM providers keep jig's limits.

  Channel frames and queues use max(the checked credential value bound,
  the 32-byte source name, the generated Identity bound), independently
  on each side; configured keys include jig's 4,096-byte ceiling, and
  workers reserve it without provider declarations. The program paths
  are retained once, separately from the per-slot spawn command paths.
  Startup checks the example's limits with its strings at their bounds,
  without starting a service. Artificial paths are never opened. A
  separate shell test prepares the example with ordinary paths.
  Program declarations survive startup; runnable program grants still
  wait for smith's program backend and jig's program sources.
- **Three loopback addresses,** Forgejo's (`listen`, `127.0.0.1:3000`),
  the clients' listener's (`127.0.0.1:7100`) and the webhooks'
  listener's (`127.0.0.1:7101`), are what a host changes to run several
  boxes on one machine, with each box's directories.

## 5. `temper-box init`

`temper-box init [DIRECTORIES] [--box]` writes a deployment that starts,
from its three directories (../configuration/directories.md) and what it
finds on the machine. Alone, it writes a bare deployment: no welcome, no
playground and no Forgejo on this machine.

- **It writes `temper.toml`,** one line (6), rendered from the file's
  table (`../configuration/file.md`, section 7). What it finds below,
  git, `claude` and the person among it, it checks and says as below,
  and writes into no file: the start finds each again. Where a bullet
  here names a member of a document it writes, that member is the
  start's document's, which the file gives (`../configuration/file.md`,
  section 4).

- **The box's parts, one flag:** `--box` adds them: the welcome's
  member; the owned Forgejo, its person and its port, the OpenID provider and
  its key (`../openid-provider.md`, 9); and the
  playground, `application.demo` with its `demo/` files and its two
  ports. `temper box`'s first run passes it (`box.md`, 1); a person may pass it
  too. The document keeps them as three members, so that splitting the
  flag later changes no format (`README.md`, section 9).
- **Refused,** exit 1, before it writes anything, naming the file: when
  the configuration directory holds `temper.toml` or `temper.json`, or the data
  directory holds `worker.secret` or, with `--box`,
  `demo/bin/git`. It never replaces a file; a person
  who starts again removes them.
- **Its directories:** the data and cache directories made and checked
  as every command makes and checks them (../configuration/directories.md
  ), and the configuration directory made the same way when absent;
  an existing configuration directory is taken as it is; and, with
  `--box`, the data directory's `demo/` and `demo/bin/`, made private
  (0o700).
- **Its files,** each created new, in this order, the document last, so
  that a configuration directory holding one holds them all, the one in
  `demo/` with `--box` alone; the scripted model's key, `demo/llm.key`,
  is the playground's, made at its start (`playground.md`), not init's:

  | File | Directory | Mode | What it is |
  |---|---|---|---|
  | `worker.secret` | data | 0o600 | 32 bytes from the kernel's random source, as 64 lowercase hexadecimal digits and a newline |
  | `provider.key` | data | 0o600 | with `--box`, the OpenID provider's signing key, made as `owned-sign-in.md`, 1's first step, and kept if already there (`../openid-provider.md`, 9); no such file when it can't be made |
  | `demo/bin/git` | data | a link | the playground's git, `temper-box fake git` (`playground.md`): a symbolic link to the binary |
  | `temper.toml` | configuration | 0o644 | the default file (6) |

  It writes no `agent.json`, and no worker part's `limits` or `agent`:
  temper writes the agent's configuration at each start, from the
  engine's figures (`../configuration/figures.md`, sections 6 and 7).
  The profile and endpoints' limits it wrote are the `agents` setting's
  default (`../configuration/figures.md`, section 5).

- **What it finds,** each written absolute:
  - *the binary,* the running `temper-box`'s own path: with `--box`, the
    playground's git link's target;
  - *git,* the `git` found on `PATH`: the worker's `git`; with none,
    `null`, written without refusing, and init says so (../git.md, section
    3). With `--box`, the playground's link, `<data>/demo/bin/git`, is
    the machine's `fake.git` (`init.md`), so that the playground's git
    is `temper-box fake git` (`playground.md`) whatever git the machine has, or none;
  - *Claude Code,* the `claude` found on `PATH`: the `path` of the
    agent's configuration's program; with none, `"fetched"`, temper's
    pinned build, fetched when a command of its source first needs it
    (`owned.md`, 6), written without a word, since Claude is offered either way
    (`../../client/pages/README.md`);
  - *the person,* with `--box`, the machine's owned Forgejo's (6): its `login` the
    name of the effective uid's entry in `/etc/passwd` (`geteuid`, then
    that file; on macOS, whose users are not in it, what `/usr/bin/id
    -un` prints), the login the person signs in to their Forgejo with; its
    `email` `LOGIN@localhost`. With no entry, or a name that is not a
    Forgejo login, is one of Forgejo's reserved names (such as `admin`),
    or is the bot's, `temper-admin` or `work`, the first repository's
    default org (`owned-repositories.md`, 1), the login is `person`, and init says so: no owned
    forge is set up until the person asks, so the person's login is
    never a reason the first run does not start;
  - *the bundle:* none to find. `clients.bundle` is always `null`, the
    binary's own (`../../client/web/bundle.md`, 1): a temper built with its
    browser starts its first run with it. From a binary built without
    one (`TEMPER_INTERNAL_BUNDLE=none`), init says the browser is not served;
    the link still signs in a terminal (`temper-box open`), and a browser
    that opens it is answered the clients' listener's page for no
    bundle (`../../client/web/serving.md`, 1), never a bare `404`;
  - *the clients' listener's port:* 8367, when a socket binds
    `127.0.0.1:8367`, else the port the kernel assigns to a bind of port
    0; the port written fixed, as GitHub requires (`github.md`, 1). A later start on a port taken is
    refused, naming it and the document, as any start is;
  - *the machine's ports,* with `--box`: 8368, the owned Forgejo's
    (6); 8369, the playground's fake forge's, and 8370, the scripted
    model's fake LLM's (`playground.md`), each by the same rule;
  - *the webhooks' listener's port:* 8371, by the same rule (6). The
    sockets, the clients', these three with `--box` and the webhooks',
    are held until all the ports are chosen, so that no two are the
    same; then `temper-box init` closes them, and `temper box`, whose first
    run ran init in its own process, keeps them, and holds each for its step
    from then on (`box.md`, 1), so that no port it wrote is free between init and
    the step's bind. The port is written fixed, since the setup host gives the
    hook's address from the document at its start (`reconcile.md`, 3); a listener
    bound to port 0, its hooks given the address it reports, is later.
- **Choosing ports for another box:** keep the first running and give
  `temper-box init --box` three separate empty directories. Its occupied preferred ports
  fall back by the rule above, and both documents name the chosen ports
  consistently, including the machine's remotes and the scripted LLM
  endpoint.
  The saved addresses stay fixed; a separate init releases its
  reservations when it exits, so it does not reserve them for a later
  box. A first-run `temper box` on empty directories keeps the
  reservations through startup. The walk `box`, step 1, and the
  `commands` page's init entry explain these choices (`temper help`).
- **What it says,** on stderr: `init: wrote <path>` for each file;
  `init: this temper has no browser (built with TEMPER_INTERNAL_BUNDLE=none):
  the browser is not served` from a binary built without its bundle;
  `init: no git on PATH: a real forge's repositories need git
  2.41 or later, set as workers[].git` when there is none; with
  `--box`, `init: LOGIN cannot be a Forgejo login: the owned Forgejo's
  person is person` when the login falls back (above) and `init: uid UID
  has no login in /etc/passwd: the owned Forgejo's person is person`
  with no login; `init: after starting, continue with ChatGPT or add an
  OpenAI API key from the accounts page`; and last, `init: start it with
  temper-box serve`, or with `--box` `init: start it with temper box`, with
  the flags init was given. Its stdout is empty; exit 0.
- **Nothing else:** no forge, no account, no credential, no repository
  and no store. The engine's first start makes its store; accounts,
  forges and repositories are the client's (../credentials-llm-accounts.md, section 1;
  `../../client/forge/README.md`), and the playground's forge, account, project
  and repository its start's (`playground.md`).
- **Its code:** `temper-init`, step code (`crate-layout.md`, section 1): given the facts
  above, git's and `claude`'s paths or none among them, the box's parts' or none, those
  being the person's login, the machine's ports and the scripted key's
  32 bytes, the three directories and the secret's 32 bytes, it answers
  the files, each with its directory, its name, its bytes and whether it
  is private, and, with the box's parts, the person's login, fallen back
  to `person` or not; it reads, writes and binds nothing. The binary's `init` finds
  the facts, checks the refusals and writes the files, on skein-io.
- **Each file whole:** init makes each file whose bytes it writes under a
  name of its own beside it, `NAME.partial` (`temper.toml.partial`),
  writes all its bytes, gives it its mode and renames it to `NAME`, never
  over an entry there (skein-io's `Rename` with `no_replace`, so it still
  never replaces a file); the link is whole as it is made, and
  `provider.key` is published whole by its own maker
  (`../openid-provider.md`, 9). A reader of the directory finds each file
  absent or whole, never begun or cut. The configuration's file is why:
  an empty or cut `temper.toml` is a file of its own, its clients'
  listener at `listen`'s default, `127.0.0.1:7100`
  (`../configuration/file.md`, section 3), a port no box holds, where the
  whole one names the port init holds; so whoever reads it as soon as it
  shows reads the port the box holds (`box.md`, 1). A write that fails
  removes its `NAME.partial`, and the refusal names `NAME`; a
  `NAME.partial` that a killed init left is init's own, and the next init
  removes it before making it again. Init flushes nothing to storage: it
  keeps what a reader sees, not what a crash leaves, and a flush would
  cost every init, its tests' among them, a disk's wait.
- **Checked:** temper-init's step tests check that the box's `engine.llm` is the
  owned example's with the scripted provider (6), that the bare
  document is the box's less its parts, that its worker is named
  `local` and its document names no `engine.hosts.workers` (`../cluster.md`, 1), the files' names, directories and order, and the
  machine's part with the person's login found and fallen back. The binary's
  crate tests, on scratch directories, check that each document init writes
  passes ../configuration/startup.md, section 1, as `temper-box serve` checks it, with
  the agent's configuration generated at start, at the fixed ports and at kernel's
  ports, always distinct, with and without `claude` and git, the
  Anthropic provider, its sources, its program, both its endpoints and
  its model in both documents either way, the program's `path` the
  `claude` found or `"fetched"`;
  a second init while the first holds its five listeners, on separate
  directories, writes disjoint ports and matching listener, remote
  and scripted LLM addresses in both documents; `clients.bundle` always
  `null`; each refusal writing nothing, the person's fallback login
  among them; the files' modes; the link's target; and, over scripted
  operations, a short write among them, that a file's name is entered by
  its rename alone, once every byte is written. A box on a fresh init,
  among those tests, reaches `temper-box serve`'s listening with no forge
  and every group dormant: no `forge-N` directory, no group's file and
  nothing in the cache. The process
  tier starts a box on empty directories (`testing.md`, 4), and a story of its own
  starts the shipped box the same way and reads its welcome's Model step,
  ChatGPT's and Claude's cards, with no `claude` on `PATH` (`testing.md`, 1).

## 6. The default file

What `temper-box init` writes as `temper.toml`, with `--box` or
without: one line, `listen`, under the file's two header lines
(`../configuration/file.md`, section 7), and `webhooks` only where the
port after `listen`'s isn't free. Everything else the start's document
holds is a default, a constant or a derivation of the file's reader
(`../configuration/file.md`, section 4), or a setting the store holds.

- **What the file gives a box:** the clients' listener at `listen`; the
  webhooks' listener at its next port; the first owner the process's
  user, `LOGIN@localhost` at the printed link's provider (5); one
  worker in the process, `local`, its secret `worker.secret`, its places
  its setting's (`../configuration/figures.md`, section 4); with
  `provider.key` in the data directory, the OpenID provider of
  `../openid-provider.md`, 9; no Google sign-in, no push and no bundle
  of another build.
- **What the start finds,** at each start rather than in the file:
  `git` and `claude` on `PATH`, `claude` fetched where there is none
  (`../configuration/figures.md`, section 6), unless the file's
  `[programs]` names one; the owned Forgejo's person (5); the fake
  forge's git, `demo/bin/git`.
- **Sized for real work** by the stock (`../configuration/stock.md`),
  with no override: limits, LLM providers and the agents' figures are
  settings with the stock's defaults (`../configuration/limit-settings.md`;
  `../configuration/providers.md`; `../configuration/figures.md`,
  section 5), the welcome is the box's (`../configuration/settings-kinds.md`,
  1), and a forge's place is chosen at its set-up (`place.md`).
- **No forge, no project:** a first run's store holds none; the person
  makes each from the client, none needing a restart (`owned.md`, 5;
  `github.md`; `reconcile.md`, section 5; `playground.md`).
- **Its box's steps** (`box.md`, 1): `temper-box serve`; the fake kind's
  group and the owned kind's, each dormant until its forge is set up.

## 7. Open questions

- **A start holding the engine's documents to temper's clients** (`init.md`, 4):
  no start compares `documents.text_bytes` with what the web and terminal
  clients receive, so a deployment past 512 starts, and those clients
  refuse a document whose text is longer. A test holds `temper-box init`'s
  documents to them; a deployment's own override is held by nothing.

- **The deployment's own UX:** what `temper-box init` alone writes and says
  beyond `init.md`, 5, and how a server is set up. For now it is the cheapest
  bare deployment.

- **Flags of their own** (`--welcome`, `--playground`), when a
  deployment wants some of the box's parts and not others (`init.md`, 5).

- **Four agents on a laptop** (`init.md`, 4, 6): measure their combined resident
  memory, including any program an agent launches, after landing. The
  box-and-serve figures in `README.status.md` exclude agent processes and
  do not size four of them. Each agent declares 2 GiB, carried unenforced;
  the start checks slots and their related limits, without comparing that
  declaration with laptop memory. The default is four slots, reversible
  by the person; workspace disk use depends on the repositories cached
  in the four workspaces. The process, browser and live checks follow
  landing (`../../testing/README.md`, section 7).

- **Discovering models per account** (`init.md`, 6): provider-list reads and their
  retained names are the catalogue's lists step
  (`../../draft/model-catalogue.md`, sections 5 and 7). Default: the binary's
  stock and model settings added by name through Settings, Models or
  Ask temper; neither generated configuration document holds models.

- **The LLM providers out of the document,** each a design of its own;
  the scripted provider, the playground's (`playground.md`), may become the binary's
  stock first, its endpoint the fake LLM's port, the machine's.

- **Good defaults for a person's real work:** landing rules and the
  memory bound. Default: `init.md`, 6's, refined once a first run works; the
  charters and limits are sized for a project of fabrig's scale
  (../configuration/stock.md).

- **A task's text past what the clients receive** (`init.md`, 4). A client reads a
  spec in pieces of `documents.text_bytes`, 512, where the request
  `first-goal-fixes` of 2026-11-05 has 8,192. Going past 512 needs the web and
  terminal clients' `text` raised (jig's `client/domain/contract/reads.md`, 1).
  Default: 512. The user's to choose, with no answer yet. A run's `read_task`
  is outside it where its worker or its process's local agent names a reply
  bound, reading in that room (`../../domain/routing.md`, 2).
