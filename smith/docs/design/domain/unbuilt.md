# smith's domain: unbuilt

What smith's domain design (the domain README, host.md, run.md, run-start.md, run-messages.md, budget.md, session.md, tools.md, turn-parts.md and their status files) asked for and the code hasn't built, and the decisions it left open. One line each; the map is [`README.md`](README.md).

## Containment

- An agent process spawned in one of skein's contained process trees, with a view of the file system in which only named directories are writable, and gone only once io proves the tree empty; today the host spawns it as a plain child in a process group (domain README; host.md; their status files).
- A command and a check run in the workspace's view through skein's contained trees: writing only the writable directories, every git directory read-only to them, searches and listings seeing every directory read-only, with resource limits per tree; today a command runs under `sh` in its own process group with the agent user's permissions, so host absolute paths stay aliases (tools.md; its status).
- Host absolute paths as aliases go once contained trees give the workspace fixed mounts, which the tools then accept (tools.md).
- An isolated local agent: the local host spawning its agent by choice, once contained trees give a process more containment than the inline agent has (host.md).
- Question: whether, in one process, commands still run under a per-run cgroup, so cancelling a run stops all it started (host.md).

## Hosts and agents

- Live content in one process: the inline agent's LLM deltas reach the host's owner, as a spawned agent's do; today `smith-protocol-llm` hands deltas over only for a channel's ask, and the local service reads a spawned agent's alone (host.md; its status).
- A grant that fails for an account the starting local chat already holds, such as a refresh that fails, ends that account's request alone; today it reaches the starting chat as the answer to an account request, aborting when none is waiting and counting as another account's answer when one is (host.md's status).
- Several runs in one agent process, for a host with many short runs (host.md).
- A connected agent: a daemon a host connects to instead of spawning, supervised without its process (host.md).
- An agent that outlives its host, adopted by the host's next start (host.md).
- Question: a host without a durable record that offers host tools that write: refused by rule, or allowed with a warning to the LLM (host.md).
- Question: whether the local service's and the local fronts' own words for the person (sign-in, an unknown model, a chat's status, tool and notice lines) move to the local protocol's terminal, which renders the rest (host.md).
- Question: whether the parent face `smith-host-domain` and the inline agent share moves to a crate of its own, so a host may link one kind of agent without the other (host.md).

## The run

- Threshold notes: as a run's time and turns pass set marks, a note telling main what is left, offered as messages mid-work are, as text the run wrote with no name (budget.md; its status).
- MCP servers as a tool source: their tools listed by each server, offered beside the others, and called as opaque payloads through the protocol layer, the local host's configured ones included (run.md; session.md; host.md).
- Work beside sub-agents: a read-only parent working beside one writing child that holds the lease, with messages to it mid-work, a rule for when results join, `finish` and `deliver` waiting for or closing live children, and no parking with them live (run.md).
- Write scopes over directories for sub-agents, with contained trees, so writing children may run side by side (run.md).
- Asynchronous sub-agents, whose budget shares become reservations and to which messages may go, under the same terminals (run.md).
- Question: whether a silent check's feedback should carry more than what its process wrote; the default keeps that evidence, with the path and the time given, and no generated progress or longer timeout (run.md).
- Question: whether a sub-agent may be given a result contract of its own, rather than its final message (run.md).
- Question: whether the run keeps a cut sub-agent answer's rest for its asker to read by a continuation; the default keeps nothing past the cap (run.md).
- Question: whether a run's refusal of its start for policy wants an answer kind of its own, rather than failed (run.md).
- Question: whether conventions live in the charter, or in the agent's configuration with the charter overriding (run.md).
- Question: whether `## Budget` should show a share of spend, as a fraction, to help a model plan (run.md).
- Question: whether the answer marks an accepted result that came in the wind-down, so a host can tell a finished task from one the budget cut short (run.md).
- Question: whether sub-agents' thread ordinals continue across activations, kept with the transcript, waiting on a capture showing a provider keeps state per thread (run.md).
- Question: whether the system text calls the workspace "workspace" or "checkout"; it says "checkout" and `## Checkout` today, and a request asked that the word stay only where git's checkout is meant without changing behaviour (run.md; run-start.md's status).
- Question: whether a sub-agent may open from its parent's transcript, bounded by its limits and counted in its share, so it starts warm (run.md).

## Sessions and turns

- Provider-native compaction: a dialect's own compaction items replayed verbatim, as an optimisation of the summary compaction (session.md).
- Question: whether a later transcript version keeps a provider-neutral form of opaque blocks, so carrying a window over to another provider loses less (session.md).
- Question: whether a compacted window also keeps the last results, beside the task, the summary preamble, the summary and the held-back messages, for the history probe to measure (session.md).
- Question: whether the summary is every text block of the compaction's answer, or only those a dialect marks as the answer rather than working notes (session.md).
- Question: whether the session appends a note of a job's end between completions, by the path messages mid-work take, rather than the model learning it only from a `job` call (session.md).
- Question: whether charging the reservation for an unreported input or output count is right, to confirm against each dialect's reporting (session.md).
- Question: whether skein's seam carries the kinds a world counts, such as full cells, so a campaign names one that fell in no case (session.md).
- Question: whether calls past a completion's bound fail the completion, or skein skips them and the session answers them as not run (session.md).
- Question: whether a provider's per-turn routing token is worth carrying within a turn, never kept in a transcript, if a probe shows so (session.md).
- Question: whether a resumed turn's host calls answered from an earlier activation's record name what they made; the default names nothing, as a call told in a waking prompt does (turn-parts.md).
- Question: whether a local host asks for turn parts; the default is none until it keeps its place across a restart (turn-parts.md).

## Tools

- A job's standard input: writing to a running job, which `job` cannot do (tools.md).
- A run's own environment: a typed, bounded charter overlay on the configuration's environment, merged in one place, once a host needs one (tools.md).
- Search's `rg --json` lines read through skein-json's whole-buffer parse or a feed, as a request asked that no step crate outside skein-json drive its tokenizer by hand; `smith-protocol-machine`'s search drives it with its own step bound (tools.md's status).
- Question: whether a `job` call's wait also ends when the job writes something new, which would wake a streaming build at every line; a poll waits for the end today (tools.md).
- Question: a code graph, indexing a workspace for codebase-memory-mcp served as an MCP tool source, and who keeps the index (tools.md).
- Question: whether a path's bound as resolved counts from the working directory rather than the workspace's root, since with one directory the LLM is never shown that name (tools.md).
- Question: whether an absolute path that reads both as a host alias and as `/name/...` is refused as ambiguous rather than read as the alias (tools.md).
- Question: whether skein-io makes its environment-name printer public, for `smith-protocol-machine`, skein-io and skein-sim to share one (tools.md).
