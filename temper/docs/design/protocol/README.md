# temper's protocol layer

## Purpose

How temper composes jig's protocol layer with components of its own into
the processes of its binaries: the engine, its workers, their agents and
the clients' listener. It turns bytes into the domains' entities and back
([the domains' map](../domain/README.md)), and serves whoever deploys,
runs or upgrades temper. Five parts are areas of their own:
[configuration](configuration/README.md), [the forge](forge/README.md),
[the forge's setup](setup/README.md), [the checkout's git](git/README.md)
and [a repository's `.temper/`](temper-dir/README.md).

## Ideas

- **Translation, and nothing else.** The domain decides deadlines,
  retries and what a failure means; the protocol layer runs a call, its
  timer and its one attempt. Nothing is parsed in a domain.
- **jig's layer, composed.** jig ships the store, the workers' channel,
  LLM accounts, the clients' component and configuration; temper's
  services own them as children and route between them as jig's
  reference service does. temper adds the forge component (skein's
  forge kit) and the setup host, the git component, its parts on jig's
  channel, its families in jig's store, its git identities, its host
  tools, and the clients' listener with its wire.
- **Generated records.** temper's records on the channel, in the store
  and on the client's wire come from schemas by skein's generator; a
  domain value translates to and from them by total functions.
- **A shape from the document alone:** standalone (the engine and one
  worker in one process, joined by the in-process name `workers`), an
  engine alone, or a worker alone dialling it on loopback. The cluster,
  an engine alone and its workers alone as processes of one machine, is
  the process tier's, never a deployment's.
- **The binaries:** `temper-box`, the whole product for trying temper;
  a deployment's `temper-engine`, `temper-worker` and `temper-agent`, a
  binary per process; and the client, `temper` (the terminal and `temper
  ctl`). Each has its own command table and links only its package's
  dependencies.
- **Two halves, one composition.** The engine's service and the worker's
  are each a component and a service alone; `temper-service` drives both
  on one process for standalone.
- **Agents and git are child processes,** each in a process group of its
  own, which a stop signals whole. A worker holds no store.
- **Secrets never reach a domain.** A domain names a credential by
  number and generation; values live in the protocol layer's tables and
  in jig's secrets' store, each forge's records under temper's tag.
- **The engine makes no LLM call.** Runs are on workers, each in an
  agent process: smith's agent over its direct backend or a program's
  (Claude Code). temper's host tools, the charter and a run's result are
  translated in one place, the engine's.
- **Frozen wires, kept stores.** Each wire's version is frozen once a
  build ships it; a mismatch costs no task. A stored family changes by
  defaults, former names and jobs, never a version move, and older
  stores open down to the floor. An upgrade works on a copy, a new
  generation made active once it restores as any start does; `upgrade
  --check` rehearses it, and `upgrade --back` goes back before the new
  generation's first commit. A checkpoint is a deployment's state at
  one commit, restorable by a later build.
- **People's sign-in:** Google's OpenID on a deployment's public
  address, and a box's own OpenID provider for its owned Forgejo.
- **Documentation compiled in:** `temper-docs` holds every help page as
  data, one table of six kinds, read by `temper help`, agents and Ask
  temper, each page checked against the code it describes.

## Invariants

- A call goes out once and ends once, with a failure the domain's
  vocabulary defines; there are no retries below the domain.
- A document of no known shape, or of another binary's, is refused
  naming the path that departs from its nearest shape.
- Every stop settles its effects in flight first. No worker outlives
  its engine in standalone: a stop drains the engine, then cancels the
  worker's runs, settling their claims as interrupted so that no task
  spends a try.
- Each process has its own configuration, data and cache directories.
- An agent's environment holds no credential; a git identity's value
  reaches a worker by grant alone.
- What two binaries share is a crate each links, never one binary's
  package; a table test holds each binary's closure, and its exceptions
  only shrink.

## Edges

- **jig:** the layer's parts
  ([jig's protocol map](../../../../jig/docs/design/protocol/README.md)).
- **smith:** the agent shell, its host protocol and programs.
- **skein:** io and the shell, command tables, the forge kit, HTTP,
  OAuth and the codec generator.
- **The domains** read entities alone; **the client**
  ([its map](../client/README.md)) speaks the clients' wire; the command
  line is [the CLI's](../cli/README.md); the tiers below the domain are
  [testing's](../testing/README.md).

## Decisions

- Standalone first: one person's machine needs no TLS or containment;
  hosts apart come later.
- A binary per process for a deployment, beside the box: each links only
  what it runs.
- Crates, not Cargo features, choose what a binary links, so one built
  alone links what it links in the workspace.
- The cluster is a test shape of the same binary, not a deployment.
- `temper-engine` links the box's machine and the fakes, to check a
  document's box limits and demo member as the box does.
- temper keeps its own host-tool vocabulary beside jig's charter
  translation, rather than jig's tools.
- Agents run as processes, not inline: one process per run.
- HTTP/1.1 only: Forgejo serves it.
- Names resolve at start (GitHub's at first need); a restart resolves
  them again.
- Help is compiled in and English only; no site renders it.
- The records upgrade, the formats on disk don't: skein-kv's frames and
  the transcripts' framing keep their versions.

## In the code

- Binaries: `temper/bin/temper-box`, `temper-engine`, `temper-worker`,
  `temper-agent`, `temper`; their shells `temper-shell`,
  `temper-service-shell`, `temper-engine-shell`, `temper-worker-shell`,
  `temper-box-shell` and `temper-agent-shell`.
- Services: `temper-service-core`, `temper-engine-service` with its
  `-component`, `-startup`, `-stock` and `-vocabulary`,
  `temper-worker-service`, `temper-service`.
- Records: `temper-protocol-store`, `temper-protocol-store-codec`,
  `temper-protocol-records`, `temper-protocol-records-forge`,
  `temper-protocol-worker-wire`, `temper-client-protocol-wire`.
- The LLM's translation: `temper-engine-smith`. Help: `temper-docs`.
- Worlds: `temper/tests/one-process`; the cluster's description in
  `temper/testing/temper-box-kit/fixtures/cluster`.

## Contracts

- Versions: [`versions.md`](versions.md).
- The store: [`store.md`](store.md), [`store-versions.md`](store-versions.md),
  [`floor.md`](floor.md), [`checkpoints.md`](checkpoints.md);
  [`store-v25.schema`](../../../crates/temper-protocol-store-codec/schema/store-v25.schema).
- The wires: [`wires.md`](wires.md), [`channel.md`](channel.md);
  [`worker-wire-v1.schema`](../../../crates/temper-protocol-worker-wire/schema/worker-wire-v1.schema),
  [`client-wire-v1.schema`](../../../crates/temper-client-protocol-wire/schema/client-wire-v1.schema),
  [`public-v1.schema`](../../../crates/temper-client-protocol-wire/schema/public-v1.schema).
- Secrets: [`credentials.md`](credentials.md),
  [`credentials-git-identities.md`](credentials-git-identities.md),
  [`credentials-llm-accounts.md`](credentials-llm-accounts.md);
  [`secrets-v1.schema`](../../../crates/temper-protocol-records/schema/secrets-v1.schema).
- Sign-in: [`sign-in.md`](sign-in.md), [`openid-provider.md`](openid-provider.md).

## Open questions

- Hosts apart: TLS on the engine's listeners, containment on shared
  hosts, a worker on another host, generations kept across starts.
- A bound on a whole stop, which a service manager's timeout now sets.
- Unbuilt work and the questions awaiting the user: [`unbuilt.md`](unbuilt.md).
