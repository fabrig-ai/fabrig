Contract: smith's settings, the TOML files and `-c` values a person writes, with their layers, keys, defaults and refusals, and the presets' registration and notices; the people and repositories that configure smith, the benchmarks' harness that pins runs with them, and the hosts reading the agent configuration it generates depend on it.

# Settings and presets

The settings of smith's product, and what its presets supply. The area's
map is [`README.md`](README.md); the commands that read them are
[`commands.md`](commands.md), the accounts and their sources
[`credentials.md`](credentials.md). The limits the declared values derive
are the [protocol layer's](../protocol/README.md); the budget and the run
they shape are the [domain's](../domain/README.md).

## Settings

### Layers

Settings are TOML, strict and bounded. Each layer overrides the one
before, key by key:

1. the built-ins: the presets and defaults (below);
2. `$XDG_CONFIG_HOME/smith/config.toml`, the user's;
3. `<repo>/.smith/config.toml`, at the top of the workspace's
   repository, or in the workspace directory when it is not one;
4. `-c KEY=VALUE`, in order;
5. flags.

- **Tables merge, values replace.** The commands' environment is a
  table, so a layer sets one variable without restating the others.
- **The repository layer shapes runs, not authority.** A repository is
  content a person may not have written. Its layer may set instructions,
  conventions, the contract, the model and effort among configured
  endpoints, and environment values. It may not set endpoints, accounts,
  trust, the credentials directory, the programs' paths, inherited
  environment names, writable caches, the trace, the deployment's values,
  or a budget above the user's. A key it may not set is refused, naming
  the file.
  - **The line.** What the layer may set is what the repository's own
    files already do to a run: its guide is read into the system text,
    its checks are its own hooks, and the agent's commands build and test
    its code with the person's authority. Its environment values are
    constants it writes, as its own scripts may export: they shape the
    commands and checks, and widen nothing a command can reach. What it
    may not set reaches past the repository: where requests go and who
    pays for them (endpoints, accounts, trust), where smith finds
    credentials and the programs it runs (the credentials directory, the
    programs' paths), what is taken from smith's own environment
    (inherited names), what is written outside the workspace (writable
    caches, the trace), and what the person pays for or reserves (the
    deployment's values, a budget above the user's).
  - **No approval.** A person never approves a repository's settings,
    and smith keeps no record of trusted repositories: an approval would
    guard nothing the repository's own files cannot already do, and
    `smith exec` and a host's runs, which no person watches, would need
    a way around it. The refusal is the boundary, checked at every
    start.
- **State** lives under `$XDG_STATE_HOME/smith`: chats by workspace and
  temporary chats, and, unless `credentials` names another directory,
  the credentials directory's files (`credentials.md`).

### Contents and defaults

A first run needs a model and an account:

```toml
model = "openai/gpt-6.1-sol"
effort = "high"

[accounts.chatgpt]
provider = "openai"
source = "sign_in"            # then `smith login chatgpt`
```

Several accounts, several per provider:

```toml
[accounts.claude-alice]
provider = "anthropic"
source = "program"            # Claude Code, signed in by `smith login claude-alice`

[accounts.anthropic-key]
provider = "anthropic"
source = "key"                # kept by `smith login anthropic-key < FILE`

[accounts.ci]
provider = "openai"
source = "env"
variable = "OPENAI_API_KEY"

[endpoints.anthropic]
account = "claude-alice"      # the endpoint's account
```

| Key | What it is | Default |
|---|---|---|
| `model`, `effort` | the main model, `endpoint/name`, and its effort, one the model declares when it declares any | none; the provider's effort |
| `credentials` | the credentials directory (`credentials.md`) | `$XDG_STATE_HOME/smith` |
| `profile` | the named bundle of deployment values | `standard` |
| `instructions` | the role | the task role (below): smith's own, one text for a chat and for a task |
| `chat` | the interactive chat | `default` |
| `waiting_seconds` | how long an interactive run waits before it parks | 900 |
| `sub_agents` | whether runs may delegate | off |
| `[budget]` | spend, seconds, turns and the reserve | 25 dollars, 3,600 seconds and 512 turns; a reserve of 2 turns and 300 seconds |
| `[models."<endpoint>/<name>"]` | a model's declared values, its efforts and its prices | the preset's |
| `[endpoints.<name>]` | a preset, or its dialect, program, address, TLS name, trust and headers; and its account | `openai` and `anthropic` |
| `[accounts.<name>]` | its provider, its source and the source's keys (`credentials.md`) | `anthropic`'s, named by its preset, with its `variable` and no source |
| `[programs]` | each program's path, by the program's name: `claude_code` | `claude`, found on `PATH` at startup |
| `[deployment]` | declared deployment values and policy values, a duration in whole seconds (the effective limits give it in milliseconds) | the profile's |
| `[workspace]` | directories, conventions (`guide` and `hooks`, each a relative path), the contract, delivery fields, the title field, pushes | the workspace directory; a report |
| `[environment]` | `inherit`, the names taken from smith's own environment, and `set` | the core list: `PATH`, `HOME`, `USER`, `LOGNAME`, `LANG`, `LC_ALL`, `LC_CTYPE`, `TZ`, `TERM` and `TMPDIR` |
| `[build]` | a build preset and writable caches | none |
| `[trace]` | a path and a capture policy | none |

- **Presets.** `openai` and `anthropic` each supply an endpoint of that
  name, the sources its provider takes, and their known models' declared
  values (below). The `openai` preset names no account; the `anthropic`
  preset names its endpoint's account `anthropic`, with
  `variable = 'ANTHROPIC_API_KEY'` and no source, so a first run still
  needs an account of the person's. A model a preset does not know
  declares its `window`, `output` and prices in settings.
- **Accounts.** An account is a provider and one source (`credentials.md`),
  declared under `[accounts.<name>]`, several per provider, each signed
  in on its own.
  - **A provider** is a preset, `openai` or `anthropic`. An endpoint the
    settings declare without a preset is a provider of its own, under
    the endpoint's name, and takes `key`, `env` or `none`.
  - **A name** is 1 to 32 characters of `a-z`, `0-9` and `-`, since it
    names files and a directory in the credentials directory.
  - **An endpoint's account** is its `account`. The `openai` endpoint's
    is, by default, the only `openai` account that names a source. Main's
    endpoint without an account is refused, naming the key and, for
    `openai`, the accounts it could name; another endpoint without one
    keeps its models out of the run.
  - **An account is fixed for an invocation,** as main's endpoint is
    (`commands.md`), and a run never moves to another account, at a
    limit or otherwise (`credentials.md`).
  - **A source's program** is its endpoint's: an account whose source is
    `program` on an endpoint that names no program is refused, naming
    both.
- **The run's models and accounts.** A run's charter lists main's model
  and, with `sub_agents` on, every model a preset knows or settings
  declare whose endpoint has an account whose source is not a program;
  the asking LLM names one of them, or gets main's.
  A sub-agent runs on a program only on main's account, as the models
  of main's endpoint do; another program account's models stay out.
  Every model main's endpoint declares is also the run's, so that
  `/model` may choose any of them (`commands.md`): they share main's account and
  connections, and the derivation is the largest of them. An endpoint
  with no account is one the person has not set up, so its models stay
  out: a first run with one account needs no other credential.
  - **Needed accounts** are the accounts of the run's models. Main's
    endpoint must have an account, or the command exits 2. Each needed
    account's credential must be usable (exit 3, `commands.md`). An
    account no model of the run needs is reported, and its problems are
    warnings.
  - **The agent's configuration holds the run's models only,** so the
    derivation and every relationship are those of the models the run
    may name. A model outside the run is still checked as values: priced
    above zero at every rate, and its output below its window. `smith
    check` names each model outside the run and why.
- **Prices.** A preset model carries notional prices, the provider's list
  prices, so that spend is real. A subscription account's spend is shown
  as notional, never as a charge. Every rate is positive: a model that
  costs nothing per token, such as a local one, is given notional
  prices, and settings that price a model at zero at any rate are
  refused, naming the key. The local host's unit is the micro-dollar;
  settings and the terminal use dollars.
- **Tiered list prices.** Where a provider's list price for a model rises
  past a prompt size, the preset prices the model at the highest rates a
  prompt within its window can reach, its window as settings leave it:
  Haiku 5.5 at its long-prompt rates whenever its window passes 100,000
  tokens, and each OpenAI model at its long-context rates whenever its
  window passes 272,000 tokens, so at its base rates at the preset's
  window. A charter's prices stay flat, so spend is never under-counted.
  A person who wants the lower rates declares a window at or below the
  tier's size; prices a person sets are used as set. The tiers are a
  prompt's: the benchmarks price each response at the rates its own
  prompt reaches, as the provider bills it, and smith's own spend stays
  at the flat rates its window can reach.
- **Raw byte limits are not settings.** Tests may override them; a person
  declares quantities.

### Validation

- **Each layer is read strictly.** An unknown key, a wrong type, or a
  value past its bound is refused, naming the file, the line and the
  key's path. A file holds at most 1 MiB.
- **The resolved settings are checked whole,** by `smith check`'s
  checks:
  - every relationship between declared values;
  - the budget against the profile's ceilings, and against one
    completion's maximum cost, so an impossible spend is refused before
    a run starts;
  - each model known to a preset or declared, and priced above zero at
    every rate;
  - each endpoint of the run's models resolved, and each needed
    account's source usable: a sign-in's record present and its scopes
    granted, a key kept, a variable set, and a program source's check
    usable;
  - the tools' paths, and each program a run may use.
- **A refusal names the relationship:** the keys on each side, their
  values and their layers, and the relationship's name, for example:

  ```text
  smith: budget.turns = 5000 (from -c) exceeds the standard profile's ceiling of 4096 turns
  ```

- **Startup is `smith check`.** Every command runs its checks first and
  refuses with exit 2, or 3 for credentials.
- **Settings of an earlier version are refused,** each naming what takes
  its place, since strict settings never guess:
  - `source = "borrow"`, or an account's `file`, `format` or `program`:
    "declare `provider = "openai"` and `source = "sign_in"`, then run
    `smith login <account>`";
  - a `sign_in` account's `client_id`, `redirect_uri`, `scope` or
    `token_format`: "the provider's preset gives the registration";
  - an endpoint's `identity`, `dialect = "codex"`, and the `codex`
    endpoint: "use `openai/<model>`".
- **An older local chat is refused before Store mutation,** with exit 1,
  whether interactive or headless, including /resume. The named chat lives
  under the workspace's `chats` tree in smith's state directory. Its
  words, for a missing layout record, a different store layout and a
  different transcript layout, live in
  `smith/crates/smith-local-protocol/older-chats.txt`.

Earlier startup may already prepare credentials, make directories, generate
child configuration and open traces outside the Store. An operator-configured
credentials directory inside the chats tree is an explicit exception to the
unchanged-directory claim. Explicitly colocated `-o` output may be written
after the refused Load outcome, during teardown; those later output bytes
are outside that claim. Configured local and generated child trace destinations
resolving inside the workspace's chats tree, including aliases and absent
files under existing parents, are refused before any trace open.

### Generated agent configuration

Hosts generate an agent's configuration, so it stays JSON:
`smith-agent CONFIG.json`. In the product the shell writes the agent
configuration from the presets and the resolved settings: in one process
as a value it hands the service, with no file; when it spawns an agent (a
run whose account's source is a program, and the worlds), as that JSON,
with the spawned agent's `exit_grace` derived beside it. It names each
endpoint's dialect and program, each program's path, and the programs
directory, `<credentials>/programs` (`credentials.md`); never an account
or a credential, which the run's charter and grants carry.

## Presets' declared values

The built-ins are the product's defaults: the per-model values each
preset declares, the `standard` profile's deployment and policy values,
and the defaults of a run the local host starts. Everything else is
derived from them and checked at startup. Each is validated by the
probes of the [benchmarks](../benchmarks/README.md), and moves when a
probe shows it should. Settings override any of them. The numbers are
the code's: the per-model values and the run defaults are
`smith-local-shell`'s presets and built-in layer, and the profile's
values are `smith-agent-profile`'s `standard` profile. `smith check`
prints each, with the layer it came from, and every value derived from
them.

### Per model

- **`window`** is usable input tokens, the most one prompt may hold
  with a completion's output beside it; **`output`** is the most output
  tokens, the wire's cap where the dialect sends one, and the output the
  headroom above the threshold holds for the completion whose results a
  compaction carries. **`reasoning_item`** is the largest opaque
  reasoning item, in bytes, the model returns for replay; **`head`** the
  most time from a request sent to its response's first byte; **`idle`**
  the largest gap between two events of a streaming response.
- **`efforts`** are the reasoning efforts a model accepts, each a name
  within 32 bytes, as its provider documents them for that model. They
  are the model's, not the dialect's: a provider's models differ, and
  their names change with the provider. `smith check`, `--effort`,
  `/effort` and the run's entrance refuse an effort outside the list,
  naming it and the list. A model that declares none takes any effort
  within the bound, and a provider that refuses it says so as the
  request's failure. A preset declares a model's efforts only from its
  provider's documentation, with that source, and until it does the
  model declares none.
- **The presets declare less than the models take,** so that a window is
  compacted before its cost grows and the headroom holds a likely output.
  Settings raise them, a window at most what the limits allow beside the
  output declared.
- **A model no preset knows** declares `window` and `output`;
  `reasoning_item`, `head` and `idle` default to its provider's preset
  values.

### Per provider

| | `openai` | `anthropic` |
|---|---|---|
| endpoint | `api.openai.com:443`, TLS name `api.openai.com`, `/v1/responses`, OpenAI's public Responses dialect, `openai` | `api.anthropic.com:443`, TLS name `api.anthropic.com`, `/v1/messages`, Anthropic's Messages dialect, `anthropic`, with a key |
| program | none | `claude_code`, Claude Code |
| sources | `sign_in`, with smith's registration; `key`; `env` | `program`; `key`; `env` |
| how a credential is sent | `Authorization: Bearer`, a sign-in's token or a key alike | a key, in `x-api-key` |

- **The dialects** are named `openai` and `anthropic`, in settings as an
  endpoint's `dialect`, and the local host writes each into the agent's
  configuration with its number.
- **smith's OpenAI registration,** the `openai` preset's and never a
  setting's: Sign in with ChatGPT for an open-source program, with no
  client secret and no partner key.
  - **Authorization** at `https://auth.openai.com/api/accounts/authorize`
    and the token endpoint
    `https://auth.openai.com/api/accounts/oauth/token`, with OpenAI's
    published keys for the ID token and its revocation endpoint.
  - **The entry client** `dynamic_agent_client`, used only to register:
    the first sign-in sends `agent_name_hint` `smith` and the
    installation's `ext_agent_host_id` (`credentials.md`), and keeps the
    client id the callback issues for every exchange, refresh and
    revocation after.
  - **The scopes** `openid profile email` for identity and
    `offline_access resource.invoke chatgpt.tokens.use.direct` for plan
    usage, with `chatgpt.tokens.use.direct` required for a run;
    `resource` `https://api.openai.com/v1`.
  - **The redirect** `http://127.0.0.1:<port>/auth/callback`, whose port
    alone may change between sign-ins (`credentials.md`). The callback listener
    admits a request head of at most 16 KiB and 64 header fields: room for
    a browser's roughly 2 KiB, 20-field navigation, its authorization
    query and client hints, with bounded headroom for larger codes and
    browser metadata.
  - **The condition:** OpenAI sanctions plan usage for open-source
    programs, and smith is MIT-licensed. A preset carries a provider's
    registration only on such a sanction; one withdrawn is a change to
    this document.
- **What the `openai` preset shows,** as OpenAI asks of a program on a
  person's plan:
  - at an account's first sign-in with plan usage, once: "You're using
    your ChatGPT plan. Eligible requests from smith use your plan's
    included usage; manage it at chatgpt.com/settings/usage.";
  - the usage address, `chatgpt.com/settings/usage`, in a limited
    account's last line (`commands.md`);
  - after a sign-out whose revocation is not confirmed, to disconnect
    smith in ChatGPT's settings (`commands.md`);
  - "Using ChatGPT plan" on the status line (`commands.md`), and a plan's
    spend as notional, never as a charge.
- **The `anthropic` preset carries no registration:** a `sign_in` account
  of its provider is refused. Its subscription is reached through Claude
  Code, signed in by the program's own flow, and its own loop takes a
  key.

The connection keep is a live service's policy, never how it ends:
pools close at the answer. It and the deadlines are policy values.

### The profile and a run's defaults

- **The `standard` profile** holds the declared deployment quantities and
  the policy values, under the protocol layer's names for them. A
  duration is set in whole seconds.
- **`exit_grace`** is derived: the agent's teardown bound, two `close`s,
  the event stream's `write_deadline` and its cancels' settling, plus one
  more `close` as a margin; a setting below the bound is refused.
- **The sign-in deadline,** 10 minutes, is no profile value: the
  product's client limits fix it, and `smith check` does not print it.
- **A run's waiting time** is `waiting_seconds` for the interactive
  `smith`, and 0 for `smith exec` (`commands.md`).
- **`sub_agents` is off:** children run one at a time, and the
  parallel-children probes are uncalibrated.

## Instructions

The task role is smith's own instructions: the role a run is given when
settings set no `instructions`.

- **One text, at most 4 KiB,** the same for every model, and for chats
  and tasks alike. Its words are code, in `smith-local-shell`.
- **It names only smith's own tools,** and says nothing that the run's
  own sections of the system text already say.
- **It is a run's instructions,** so it counts where a charter's
  instructions count: in the window's host part. The startup check counts
  it as written (`host-part-holds-the-role`): its 4 KiB is the text's own
  cap, never a reservation in the host part.
- **Its words cost requests,** and a change to them is proven by the
  benchmarks' suites.
