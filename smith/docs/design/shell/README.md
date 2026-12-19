# smith's shell and product

## Purpose

The shell turns smith's services into processes. It serves a host that
spawns or embeds smith's agent, and a person or a script running `smith`,
the product: an interactive chat, one headless run, a check of what a run
would start with, and an account's sign-in and sign-out. It holds the
product's settings, presets and credentials, and the environment the
agent's commands build in.

## Ideas

- **Libraries, glue binaries:** `crates/` holds libraries only, so a
  project built on smith takes the layer it needs. The root package's
  `smith` and `smith-agent` binaries parse, compose and drive.
- **The agent shell** is the process a host spawns: it reads the agent's
  JSON configuration whole before its loop, starts in skein's startup
  order, and hosts the one `Agent` adapter over the agent service.
- **The agent's document without the agent:** a host reads, resolves and
  checks its agent's configuration, derives its own limits from it and
  checks its programs' directories without linking the agent's run. The
  profile's values, derivation and checks are step code beneath the
  service; the document's reader is ordinary Rust on them.
- **The hosted face:** the part of the agent shell that reads nothing of
  the system builds for `wasm32-unknown-unknown`. The host supplies its
  base roots by name, and the configuration, seed and process ID as
  values; a root beneath no supplied root is refused, and no name is
  resolved.
- **One process:** the product composes the local service, the local
  domain owning the inline agent as its child, with the LLM, the
  machine, the chat store, the terminal and the event sink: one loop, one
  ring, no channel. A run whose account's source is a program runs on a
  spawned `smith-agent` with a generated JSON configuration, and its
  events, failures and exit codes are the inline ones.
- **Settings** are TOML in layers, strict and bounded, with presets for
  `openai` and `anthropic`. Every refusal names the relationship it
  breaks, and startup is `smith check`.
- **An account** is a provider and one source (`sign_in`, `key`, `env`,
  `program`, `none`), several per provider; its number is its name's
  hash. smith keeps its records and keys in a credentials directory of
  its own.
- **The task role:** without `instructions`, a run's role is smith's own
  text, one for chats and tasks.
- **The build environment is declared:** the commands see a named core
  list of variables and what settings set; a build preset adds its
  homes, writable caches and wrapper warnings, which `smith check`
  reports.
- **Facts in, decisions out:** a command's decision (a check's report,
  the source a logout acts on, a login's words) takes what its adapter
  found as values, so its step tests hand it facts.

## Invariants

- No crate under `crates/` declares a binary; no shipped binary links a
  testing crate.
- A shell reads whole files with std only before its loop; once it runs,
  every file and process operation is a ring operation.
- The agent configuration never holds a credential; in one process it is
  a value, never a file.
- What `compose` opens before the loop (the chat store's root, the
  private chat's parent, `-o`'s directory, a program account's
  directory) `Local` adopts as descriptors, and everything after goes
  through its kernel. A world hands its machine's descriptors through
  the same adoption: one finalizer, no filesystem trait.
- An interrupt cancels the run and a second drops it; the process ends
  only once everything it owns has reported closed and io is empty.
- The repository's settings layer shapes runs, never authority: where
  requests go, who pays, credentials, programs, inherited names, what is
  written outside the workspace and the deployment's values are refused
  there. No approval of a repository is kept.
- Credential values appear in no setting, event, trace, terminal line or
  check report; no refresh token is copied; no other program's login is
  read.
- An account is fixed for an invocation; a run never moves to another.
- Front ends render typed records, never `Debug` text, and read back no
  destination.

## Edges

- **Reads:** the [domain's](../domain/README.md) local host, inline
  agent and run; the [protocol layer's](../protocol/README.md) agent
  configuration, events, channel, programs and limits; skein's shell,
  io, OAuth driver, LLM routes and trust roots, each landed in skein
  before smith used it.
- **Read by:** people and scripts through the command line; hosts that
  spawn `smith-agent` or embed the agent; applications' hosts, which
  check their agents' configurations through `smith-agent-document`; the
  [benchmarks](../benchmarks/README.md), which run `smith exec --json`,
  read traces and `smith check --json`, and validate the presets'
  values; the worlds and end-to-end tests ([testing](../testing/README.md)).

## Decisions

- One process with no channel for the product; a spawned agent only on a
  program, which the inline agent cannot run. An `isolate` option waits
  for contained trees.
- People write TOML settings; hosts generate the agent's JSON.
- The repository layer is refused, not approved: an approval guards
  nothing a repository's files can't already do, and unwatched runs
  would need a way around it.
- An account's number comes from its name's SHA-256, never its place, so
  it is the same in every invocation.
- Credentials apart from chats, so a test gives each run scratch state
  and durable credentials.
- smith's OpenAI sign-in is an open-source program's registration, which
  a preset carries only on its provider's sanction; smith is MIT-licensed.
- Fenced by target, not by feature: the document's Unix-only fields stay
  on every target, since fencing them would have wasm32 refuse keys it
  decodes.
- On Linux an agent starts its programs through its own
  `--program-child` mode, so they die with it; on macOS directly, so an
  abort needs the host's whole tree ended.
- The root package and the shell crates keep skein's shell bans in their
  own `clippy.toml`; every `clippy.toml` bans catching a panic.
- `smith login` tells its deadline from other time-outs by the clock,
  since skein's OAuth failure doesn't say which deadline passed.

## In the code

- `smith-agent-profile`: `Config`, `Limits`, `profile`, `host_limits`
  and the checks; `smith-agent-service` re-exports them.
- `smith-agent-document`: `config`, `trace`, `program`;
  `smith-agent-shell`: `Agent`, `run`, `program_child`.
- `smith-local-service`; `smith-local-shell`: `command::parse`,
  `settings`, `presets`, `credentials`, `check`, `compose`, `Local`,
  `front`, `role`.
- The root package, `smith/Cargo.toml`: `src/main.rs`,
  `src/bin/smith-agent.rs` and the end-to-end and live tests; nothing is
  discovered.
- Worlds: `smith/tests/agent`, `agent-process`, `local`,
  `local-process`.

## Contracts

- [`commands.md`](commands.md): the command line, its output and its
  exit codes.
- [`settings.md`](settings.md): the settings, their layers and presets.
- [`credentials.md`](credentials.md): accounts' sources, the credentials
  directory and its records.

## Open questions

- The Anthropic window: whether the preset's should be the models'
  1,000,000 tokens once probes measure cost and quality there.
- Kept traces: a default place, their rotation and how long they're
  kept.
- The plan's models: which `openai` models a ChatGPT plan serves.
  Default: the preset declares them, and a refused one fails as refused.
- A chat resumed with another account is carried over. Default:
  allowed, said once on the status line.
- A chat resumed with other `--dir` directories. Default: the workspace
  is the resumed invocation's, and old paths are read as written.
- What was asked and isn't built: [`unbuilt.md`](unbuilt.md).
