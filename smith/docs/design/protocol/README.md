# smith's protocol layer

## Purpose

Turns smith's vocabulary into bytes and back between an agent and its peers: its host, its LLM providers, the machine's files and processes, and a program such as Claude Code that runs a run in place of smith's own loop. It serves the hosts that spawn or embed smith's agents (temper's worker, smith's local host), the parties that write charters and keep turns (jig's engine), and whoever reads the event stream.

## Ideas

- **Translation, nothing else:** every decision (deadlines, retries, what a failure means, whether to accept a peer) is the domain's; this layer runs the timers and attempts it is asked for.
- **Component:** a crate a consumer's protocol layer owns as a child and routes to, one per peer: the channel's half, LLM calls, the machine, a program, the event sink. No component makes the stream it runs on.
- **Codec:** a record family generated from a schema, smith's own types, stateless; a host writes a charter or reads events with no agent domain.
- **Shape:** how agent and host meet is the consumer's choice: a spawned `smith-agent` on its standard streams (temper's worker; the local host for a program run), or one process with smith's inline agent and nothing encoded (the product).
- **Channel:** one run's framed conversation with its host; the host initiates, turns are held until acknowledged within the start's window, facts and live content go only with room to spare.
- **Grant:** a credential (bearer or key) or a program source's name, named by account and generation; values stop at each side's protocol layer, and the grant chooses the backend.
- **Backend:** direct, smith's loop over skein's LLM client; or program, Claude Code as the agent's child, its tools held to smith's policy by a permission prompt and smith's MCP server.
- **Sinks:** the domain's facts are drained once, losslessly; the channel projects them content-free, dropping and counting; the event stream is complete by default, with content only under its capture policy.
- **Declared quantities and profiles:** a deployment declares a few quantities per endpoint and per deployment; a profile bundles them with policy values as step code; every limit is derived from them with checked arithmetic, and every relationship is checked at startup by name.
- **Stable prefix:** within a window, what precedes the history never changes and encoding is byte-deterministic, so a provider's cache serves it; a run's affinity, its identity and thread, rides every request.

## Invariants

- Host vocabulary is never interpreted: host tools' schemas and inputs, answers' text, messages and results' fields cross as data.
- Every payload is a record with a bound on every length, checked before anything is set aside for it.
- A credential's value reaches only its request: never a turn, fact, trace, event, charter or setting shown.
- Every format has one version, and a reader refuses any other.
- Decoding is total: every call an LLM writes becomes a typed call, or an invalid one with typed problems.
- No sink changes what a run does; only the event stream under `complete` may slow it.
- An agent process runs one run, answers, closes everything it owns and exits; its end is one phase, `Live → Answered → Closing → Closed`, bounded by io's close deadlines.
- Commands, searches and checks run in process groups of their own, not in a contained view, and the agent says so on standard error and in the event stream's header.
- Nothing of smith's holds a program's login; of it smith reads only the program's status.

## Edges

- Translates the domain's vocabulary ([../domain/README.md](../domain/README.md)): `smith-domain` on the agent's side, `smith-host-domain` on the host's.
- The product's shell composes the local host's protocol layer and generates a spawned agent's configuration from its settings ([../shell/README.md](../shell/README.md)).
- The benchmarks' harness and the live tests read the event stream through `smith-events` ([../benchmarks/README.md](../benchmarks/README.md)).
- skein gives the framed channel, the codec generator, io (files, process groups, append streams), the LLM client and its connections, JSON, OAuth and MCP; its rules for code ([programming-model.md](../../../../skein/docs/foundation/programming-model.md)) shape every component.
- temper's worker spawns `smith-agent` and writes its configuration; jig's engine writes charters, reads results, and keeps turns and pieces across builds.

## Decisions

- Components, not bundles: the consumer composes them and makes the streams, so the same crates serve a spawned agent and one process.
- Records are smith's types, not its domains', so readers and writers need no domain.
- Formats are frozen at their schema's header: a layout change moves no version, and a host converts by plans from both texts, never the agent; smith keeps no old text or translator.
- The channel is per-build: host and agent are one build, so nothing converts it.
- Content is never a fact: live content crosses only at the host's ask, in pieces, best effort.
- No byte limit is configuration: bounds compose from shared totals, never a count times the largest item, and formulas bound edges, not a process-wide heap sum.
- Until skein's contained trees exist, commands run in process groups and the agent says so, rather than claiming a view it cannot enforce.
- A program runs as its publisher ships it, on each person's own subscription, signed in through its own flow into a configuration directory of the host's, never the person's own.
- A development deployment may ask for each model request, and what a program was given, in a private directory; unasked, nothing is kept, and never a program's environment or MCP secret.

## In the code

Under `smith/crates/`:

- Codecs: `smith-channel` (with `smith-pieces`), `smith-charter`, `smith-transcript`, `smith-events`, `smith-local-protocol-codec`.
- The agent's components: `smith-protocol-channel`, `smith-protocol-llm`, `smith-protocol-machine`, `smith-protocol-program`, `smith-protocol-events`; `smith-protocol-translate` translates records and domain values for both halves; `smith-protocol-replay` makes resume copies.
- The host's side: `smith-host-protocol`, the host's half, spawning, a program source's check, usage read and sign-out, and the list read; `smith-local-protocol`, the local host's terminal, chat store, sign-in and commits.
- Above them: `smith-agent-shell` and `smith-agent-service`, the agent process; `smith-agent-document`, its configuration; `smith-agent-profile`, profiles and the derivation of limits; `smith-inline-agent`.

## Contracts

- [channel.md](channel.md): the channel between a run and its host.
- [charter.md](charter.md): the charter and the result.
- [transcript.md](transcript.md): turns and transcripts, as kept and resumed.
- [events.md](events.md): the event stream.
- [versions.md](versions.md): every format's version, and how they cross builds.
- [agent.md](agent.md): the agent process: configuration, command line, streams, exits and its commands' environment.
- [host.md](host.md): the host's side, and the local host's store, sign-in and delivery.
- [limits.md](limits.md): declared quantities, the relationships checked at startup, deadlines and effective limits' names.
- [programs.md](programs.md): runs on a program: its choice, status, sign-in, environment, terms and what it weakens.
- [programs-claude-code.md](programs-claude-code.md): running Claude Code and reading its stream.
- Schemas: `channel-v14.schema` and `pieces-v1.schema` in `smith-channel`, `charter-v5.schema`, `transcript-v8.schema`, and `local-store-v1.schema` in `smith-local-protocol`, each under its crate's `schema/`.

## Open questions

- A connected agent, a daemon a host connects to, and what its credential, lost connection and several runs mean.
- Contained trees for commands and the spawned agent, which the view, resource limits and the logins' isolation wait on.
- What is asked for and not built, and the questions that await the user: [unbuilt.md](unbuilt.md).
