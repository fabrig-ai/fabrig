# smith's domain: the agent and its hosts

## Purpose

The agent as step machines: one run, from the charter its host gives it
to the answer it gives back, its conversations with LLMs, and the tools
they use on a workspace; and, on the other side, the domains a host
embeds to run agents, and the local host the `smith` binary runs. It
serves hosts (temper's worker, jig's hosts, smith's local host, a test's
world), which decide policy while smith decides the mechanics. jig and
temper are examples here, never relied on.

## Ideas

- **A run** is one activation, started with a charter and a start (a
  workspace, the messages that triggered it, a transcript to resume,
  credential grants, its identity and activation number), and answering
  once: accepted, parked, failed (typed) or refused at the entrance.
  Nothing of it lives between runs; the transcript is the continuity.
- **Finite or Open:** a Finite run ends by `finish` with a result; an
  Open one replies, waits and parks, and its host ends the conversation.
- **The charter** carries the host's choices as data: instructions, a
  brief of titled sections, tool families, a result contract,
  conventions (guides and hooks), a budget, LLMs, a waiting time.
- **A session** is one conversation with an LLM and knows nothing of
  runs: it calls the model, runs or delegates the tools it asks for,
  tells each turn whole, and yields when the model stops calling tools.
  Main's turns are the run's transcript.
- **A window:** within one, the model, affinity, system text and tools
  stay fixed and history is only appended. Near the model's window the
  session compacts, and a summary opens a new one; a window from another
  endpoint, dialect, account or backend is carried over the same way.
- **Tools from four sources:** the workspace's (`read`, `list`,
  `search`, `write`, `edit`, `remove`, `shell`, `job`), the run's
  served ones (`finish`, `deliver`, `save`, `wait`, `sub_agent`), the
  host's, declared in the charter and relayed as the bytes the LLM
  wrote, and MCP servers, unbuilt. A write runs alone; adjacent reads
  run together.
- **The workspace:** directories side by side, the first the working
  directory, the others `/name/...`, each writable or not; a git working
  tree is a repository. Write needs the file read, edit a unique match;
  every output is bounded, its limit told; a command runs in its own
  process group with a deadline, and past its yield goes on as a job.
- **Sub-agents:** a served call opening another session on a share of
  what is above the reserve, with its own families, told its share,
  given a final turn, its answer capped. A writing child holds the
  run's lease; inspect-only children run side by side.
- **Results** are judged against the contract: a report, a verdict
  from a closed list, a change, or a declared failure.
- **Checks and delivery:** a directory's hooks judge a change by their
  exit; the host makes the checked tree durable and answers delivered,
  nothing, refused, failed or stale. `save` hands it over unchecked.
- **Messages** are named and read in order; the fence, the last read,
  covers every one before it. Main is offered them before each
  completion; a run waits for more, and parks past its waiting time.
- **The budget:** spend in the host's unit, wall time and turns. Each
  completion's most is reserved before it is made; a reserve keeps
  main's last word, and when the rest is spent the run winds down.
- **Turn parts,** for a host that asks: answers and call results told
  as they come, so a drain cuts at the answer and the next activation
  resumes the cut turn without asking the model again.
- **Facts:** what happened, content-free, lossless in the process.
- **Two kinds of agent, one face:** `smith-host-domain` supervises an
  agent process per run; `smith-inline-agent` composes `smith-domain`
  in the host's process. The local host runs the inline agent, and
  spawns a run whose account is a program.

## Invariants

- A run answers once, after every turn it tells, naming its final fence.
- Every message ends once: read, refused at the entrance, or unread.
- Within a window each prompt extends the one before.
- A run never spends past its budget, but by one completion a program
  makes.
- A host decides each call name once; names carry the activation.
- Credentials never reach the domain: grants by name, none in an
  agent's environment.
- A run acts only through its host and its workspace: it never commits
  or pushes on its own.
- Only a run opens sessions; a child never opens children; one writer
  holds the lease at a time.
- What the LLM can fix goes back to it as feedback; only the rest ends
  the run.
- A host writes the workspace only once the run and all it started are
  gone, but for the delivery it asked for; an acknowledgement means
  durable.

## Edges

- **Reads:** skein's foundation and kit: the step model, the LLM client,
  io, framed channels, OAuth; the protocol layer's codecs and limits
  ([protocol](../protocol/README.md)).
- **Read by:** the shell, which composes and configures it
  ([shell](../shell/README.md)); hosts: temper's worker, jig's hosts
  through the inline agent; the benchmarks
  ([benchmarks](../benchmarks/README.md)); the worlds
  ([testing](../testing/README.md)).

## Decisions

- Policy as data, never code in the agent: host tools, contract,
  delivery, messages and money arrive in the charter and the start, so a
  host runs smith's stock agent.
- Siblings share no types: the run and the session meet only through
  translations in `smith-domain`, so each has its own world.
- Fixed, then appended: providers cache the prefix; editing or eliding
  old results in place was turned down.
- Time and spend plan the work; turns only guard the loop, since a
  turn's worth differs by tool and provider.
- Every rate is positive, and a flat-rate host prices notionally, so
  spend bounds how many completions a run makes.
- No spend shown to the model: the host's unit means nothing to it.
- A reserve for main's last word rather than a hard stop, so a run that
  runs out still finishes with what it has.
- Retrying a failed run is the host's, across runs.
- The inline agent is a crate beside `smith-host-domain`, not a mode:
  they share only their vocabulary, carried as values, never bytes.
- An agent counts its host's silence only while it waits on the host:
  host keepalives would change the channel's wire.
- No nested sub-agents: a child does its work itself.
- Search is `rg` run as its own process.

## In the code

- `smith-domain`: the agent's root, `Domain`, `step`, `fire`,
  `resume`, `Config`.
- `smith-domain-run`: `Charter`, `Mode`, `Answer`, the inbox, the lease
  and the budget gate.
- `smith-domain-session`: a conversation, its compaction and limits.
- `smith-domain-tools`: `Authority`, `Path`, the tools' calls, jobs.
- `smith-host-domain` (its `parent` face), `smith-inline-agent`,
  `smith-local-domain` (the chat machine).
- Worlds: `smith/tests/run`, `session`, `tools`, `host`, `local`,
  `agent`.

## Contracts

- [`host.md`](host.md): what a host and an agent process owe each other,
  and how credentials reach a run.
- The channel's, charter's and transcript's schemas are the protocol
  layer's ([protocol](../protocol/README.md)).

## Open questions

- Whether a project may compile owned tools into the agent, or add them
  only through MCP servers.
- Workspaces beyond directories: a remote filesystem, an object store, a
  sandbox, mounted as directories or offered as host tools.
- What was asked and isn't built, and the questions it left:
  [`unbuilt.md`](unbuilt.md).
