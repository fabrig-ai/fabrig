# smith's design

## Purpose

smith is the agent kit: what a flexible LLM agent does, whatever it is
for. Conversations with any provider, tools (its own on a workspace, its
host's, MCP servers'), sub-agents, budgets, results judged against a
contract, changes checked and handed over, transcripts to resume from.
The same crates build `smith`, an agent with standard features that runs
on its own or under any host that speaks its protocol. It serves hosts
(temper's worker, jig's hosts, smith's local host, a test's world), the
projects that import its layers, and a person or a script running
`smith`.

Its areas, one line each:

- [The domain](domain/README.md): one run from charter to answer, its
  sessions with LLMs, the tools on a workspace, and the host's side,
  local host and inline agent included.
- [The protocol layer](protocol/README.md): the channel, the charter,
  transcripts, events, LLM calls, the machine and programs in bytes,
  with the declared quantities every limit derives from.
- [The shell and product](shell/README.md): the agent process a host
  spawns, the `smith` command line, its settings, presets and
  credentials.
- [Testing](testing/README.md): skein's strategy applied to smith, its
  worlds, fakes, faults, parks, drawn agent and shapes.
- [Benchmarks](benchmarks/README.md): real agents on real models,
  probes, fixtures and repository tasks, and the parity verdict against
  Codex.

## Ideas

- **Not only a coding agent:** a chat assistant, a researcher, a
  triager, a reviewer, an operator acting through its host's tools, a
  coordinator of other agents and a producer of code changes are runs of
  the same agent, told apart by their charters. Nothing in smith assumes
  code, repositories or a workspace.
- **One vocabulary, two kinds of agent:** an agent runs one run at a
  time, either as a process its host spawns, over one channel, or inline,
  as smith's domains in the host's process, speaking the same vocabulary
  as values. A host starts runs, serves what they ask of it and hears how
  each ends.
- **Policy is data:** a host shapes a run entirely by its charter and its
  answers: instructions, a brief, the tools it may call and those the
  host serves, what counts as done, where to look for checks and guides,
  a budget, its LLMs. smith interprets no workflow vocabulary.
- **A workspace is optional, and generic:** a run may be given
  directories, some writable; one that is a git working tree gets git's
  protections and may start from a merge in progress. A run without one
  works through its host's tools and its messages. A change is what the
  writable directories hold, checked; what making it durable means is the
  host's.
- **Any model, any provider:** the conversation vocabulary is
  provider-neutral, each provider's API is skein's shared LLM client's,
  and a run may give its sub-agents other models. A program such as
  Claude Code may run a run in place of smith's own loop, held to smith's
  policy.
- **Failures are visible:** the LLM sees what went wrong, bounded in
  size (a failing check's output, an edit that matched nothing, a result
  that broke its contract, a host's refusal in its own words). The
  operator sees a run's, an agent's and a host's failures typed and in
  words, never in what the LLM is told. A failure is never replaced by a
  fixed message.
- **skein's layering:** every part is a domain, a protocol layer and io,
  so a project built on smith imports the layer it needs: the domains in
  its worlds, the codecs to write a charter or read transcripts and
  events, the components to talk to an agent, the shells and binaries to
  run one, or everything in one process.
- **The domain is complete:** a world of domains and fakes runs
  everything an agent does, with no protocol and no io.

## Invariants

- smith names skein alone of the other trees; jig and temper are
  examples in its design, never relied on.
- Production domains are step code under skein's rules, and a generic
  mechanism smith lacks lands in skein first.
- A run acts only through its host and its workspace, answers once, and
  never commits or pushes on its own.
- Host vocabulary crosses as data: host tools' schemas and inputs,
  answers, messages and results' fields are never interpreted.
- Credential values reach only their requests: never the domain, a turn,
  a fact, an event, a charter, a setting or an agent's environment.
- Every format has one version, and a reader refuses any other.
- Every byte and count is bounded, derived from declared quantities and
  checked before anything is set aside for it.
- No crate under `crates/` declares a binary, and no shipped binary links
  a testing crate.
- Benchmarks are never a gate: no gate check runs an agent.

## Edges

- **skein:** the code's rules, its
  [programming model](../../../skein/docs/foundation/programming-model.md)
  and [testing strategy](../../../skein/docs/foundation/testing-strategy.md);
  the step model, io, the framed channel, the codec generator, JSON, the
  LLM client, OAuth, the shell, the simulator and the test kit. smith
  keeps no second copy of what skein holds.
- **jig:** its engine writes charters, reads results, and keeps turns
  and pieces across builds; its hosts embed the inline agent; its worlds
  run smith's fake model, count shapes in its vocabulary and pair park
  kinds with their wakes.
- **temper:** its worker spawns `smith-agent`, writes its configuration
  and serves its runs; its composed world calls smith's blame judge and
  inspection adapter.
- **Programs and providers:** Claude Code as it ships, on each person's
  own subscription; Codex and Claude Code as benchmark arms; the
  providers' APIs through skein.
- **The repository's tools:** the [tiers](../../../tools/tiers/README.md)
  that run smith's suites, and the
  [shapes reader](../../../tools/shapes/README.md); the repository
  step's boundary test holds the ban lines of smith's `clippy.toml`
  files.

## Decisions

- Policy as data, never code in the agent, so every host runs smith's
  stock agent and smith keeps no roles, task kinds, verdict names,
  forges, branches or pull requests.
- Components, not bundles: a consumer composes the protocol crates and
  makes the streams, so the same crates serve a spawned agent and one
  process.
- The inline agent is a crate beside the host's spawning domain, not a
  mode; the product runs it in one process with no channel, and spawns an
  agent only for a run on a program.
- Records are smith's types, not its domains', so a host reads and
  writes them with no agent domain.
- Formats are frozen at their schema's header; a host converts across
  versions, never the agent, and smith keeps no old text or translator.
- A window is fixed, then appended, so providers cache its prefix;
  editing old results in place was turned down.
- Time and spend plan the work, turns only guard the loop; a reserve
  keeps main's last word rather than a hard stop.
- Retrying a failed run is the host's, across runs.
- Until skein's contained trees exist, commands run in process groups of
  their own and the agent says so, rather than claiming a view it cannot
  enforce.
- People write TOML settings; hosts generate the agent's JSON
  configuration.
- Benchmarks are not tests: a finding is reproduced in the lowest tier
  that shows it, and the probe stays as evidence.

## In the code

- `smith/crates/`: libraries only. `smith-domain` and its
  `smith-domain-run`, `smith-domain-session` and `smith-domain-tools`;
  `smith-host-domain`, `smith-inline-agent` and `smith-local-domain`;
  the codecs `smith-channel`, `smith-charter`, `smith-transcript` and
  `smith-events`; the components `smith-protocol-*`; the agent process's
  `smith-agent-profile`, `smith-agent-document`, `smith-agent-service`
  and `smith-agent-shell`; the product's `smith-local-*`.
- The root package, `smith/Cargo.toml`: the binaries `smith` and
  `smith-agent`, and the end-to-end and live tests.
- `smith/testing/`: the kits and each crate's fixtures; `smith/tests/`:
  the worlds and `fake-claude`.
- `smith/benchmarks/`: `smith-bench`, its tasks, suites, agents,
  baselines and summaries.

## Contracts

Each area's map lists its own:

- [The domain](domain/README.md): what a host and an agent process owe
  each other.
- [The protocol layer](protocol/README.md): the channel, charter,
  transcript, events, versions, the agent process, the host's side,
  limits and programs, with their schema files.
- [The shell](shell/README.md): the command line, settings and
  credentials.
- [Testing](testing/README.md): the shapes vocabulary.
- [Benchmarks](benchmarks/README.md): tasks, results, isolation and the
  parity verdict.

## Open questions

- Contained trees, skein's, span every area: the spawned agent's and
  its commands' view, an `isolate` option, logins out of a run's reach,
  writing sub-agents side by side, and containment in the real loop
  wait on them.
- Each area keeps its own open questions in its map, and what was asked
  and isn't built in the `unbuilt.md` beside it.
