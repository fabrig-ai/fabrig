# Agents and their hosts

## Purpose

Where an application's agent runs and jobs execute, and what hosts them:
the contract between the core and a host, the hub that keeps each
hosted run's lifecycle on a worker's slots, the agent (smith's), the
application's workspaces and jobs, and the translation of the core's
charters, messages and results into smith's terms. It serves the
engine's fleet, which places work on hosts, and each application, whose
worker roots compose a hub.

## Ideas

- **smith is the agent.** jig ships no agent and builds nothing of its
  own into smith; applications differ by their charters. An application
  has no agents, agents in the engine's own slots, or agents on workers;
  a charter says which hosts may run it.
- **The host contract:** down, an assignment, messages, call answers,
  grants, acknowledgements and a cancel; up, a hello stating the host's
  slots, stop bound and agent's bounds, then turns, calls, facts and
  one answer, each fenced by its run's attempt.
- **The hub** hosts runs and jobs on a fixed number of slots: admit,
  prepare, start, relay, park or end, then stop, save, release, answer.
  A cancel, lost contact, shutdown or an agent's fault takes the same
  tail. It knows nothing of processes, channels, a workspace's contents
  or the core.
- **The worker's root** composes the hub, an agent capability and,
  where it has them, a workspace and a job capability, translating
  between them by small total functions. It admits by a watermark and
  keeps nothing durable.
- **Two agent capabilities, both smith's, one parent face:** agent
  processes (`smith-host-domain`: a process per run, its channel over
  pipes, a progress watchdog, cancel then kill, program backends), and
  `smith-inline-agent` (smith's domains in the host's process, no
  containment, the direct backend only).
- **Workspaces are the application's:** prepare items under a
  workstream key, deliver (checked, from `deliver` or `finish`) or save
  (unchecked, with a deadline), release to a cache or discard. One
  operation at a time, deadlines given as data, no credentials on disk.
- **Jobs** are runs without an agent: the job capability runs a declared
  kind in the workspace; its delivery is its one effect; no save.
- **The charter's translation** (`jig-protocol-charter`) assembles
  smith's charter from the core's run charter, brief and sources, decides
  `deliver`, `save` and `modify`, puts a run's hand-over and its messages
  together, and reads results back.
- **Program sources:** one login directory per source; the hub's source
  machine times checks and sign-outs, one at a time, taking no slot.
- **Asks:** a host's application asks the engine's, bytes both ways.
- **Pause:** taking, paused, draining, drained; a stop wins over it.

## Invariants

- The hub links no smith crate. It carries smith's payloads (charter,
  transcript, turn bodies, call names, results, identity) as bytes it
  never reads; its root hands each out to its protocol layer, which
  decodes or encodes it with smith's codecs, keeps no state, and hands it
  back in order. An application without agents never links smith.
- The hub arms no timers: its root bounds every wait.
- Every assignment is answered once; a refused start is freed at once,
  never kept.
- Turns, parts and answers are kept until the engine acknowledges them,
  and sent again after every hello and after a busy backoff. The hub
  acknowledges a turn to its agent once taken; past its room the agent
  waits. A stopping run's turns are taken whatever the room.
- Attempts are fenced: what a stale attempt sends is dropped, a
  cancelled run's calls are answered unavailable, and a fresh assignment
  for a hosted attempt is refused busy. The engine holds the claim; the
  hub never retries.
- Nothing touches a workspace while anything of its run may; a delivery
  begun settles, and what it made counts.
- Every message ends once: read, refused (by name, with smith's reason,
  riding the next turn or the answer), or unread past the answer's
  fence; refused or unread, it stays in the task's inbox.
- Facts are best effort and decide nothing; a live piece goes up only
  from a live attempt's agent, of an asked kind, before its turn.
- Credentials never sit in an agent's environment or a workspace: they
  come as grants, and a program's login stays in its source's
  directory. A worker keeping a person's logins takes only the runs that
  person's accounts pay for.
- A run without `deliver` gets no `modify`; its `shell` stays as its
  policy grants.
- `Cancelled(Contact)` past a lost link's grace and `Cancelled(Shutdown)`
  are interruptions, never the run's fault.

## Edges

- **The engine** ([map](../engine/README.md)): the fleet admits hellos,
  places, fences and commits, by its hosts' port; its protocol layer
  decodes calls and asks.
- **The channel** ([map](../../protocol/channel/README.md)) carries the
  contract; its wire forms are its contracts.
- **Tasks** ([map](../tasks/README.md)): the inbox and message bound,
  result contracts, and the failure classes a hold counts.
- **smith:** its parent face, its codecs and charter, and the limits a
  run's start must meet.
- **Applications:** worker roots, workspaces, job capabilities, asks;
  one with its own tools, as temper, puts its hand-over together.

## Decisions

- One hub for every shape, not one per shape: one lifecycle, tested once.
- The worker dials the engine, never the reverse, so a worker runs
  wherever it reaches the engine; the engine's root holds no hub, its own
  slots being a worker in its process.
- Bytes in the hub, not smith's types: the core stays free of smith.
- The engine runs no commands for its agents, so its own slots have no
  workspace; a worker composes the inline agent only by its root's
  choice, since it gives up containment.
- A call is named by its bytes both ways; the hub's own handles never
  cross the link.
- Failures are typed with bounded detail never shown to an LLM; a model
  failure is named by structured fields, and an unsent outage counts as
  infrastructure.
- An invalid start spends a permanent try, naming why; a host's own
  transient cause fails as infrastructure, not busy, which would keep an
  idle worker out.
- The sender's label gives a person or task by number and the deployment
  by the word `deployment`.

## In the code

- `jig-domain-link`: the link vocabulary (`Assignment`, `LinkUp`,
  `LinkDown`, `Hello`, `RunFailure`, `ModelFailure`, `Exceeded`,
  `PauseState`).
- `jig-domain-host`: `Hub` and `step`, `Limits` (the `hub.*` settings),
  the boundary (`Event`, `Request`, `FromAgent`, `ToAgent`, `ToJob`),
  and the source machine.
- `jig-protocol-charter`: `assignment`, `charter`, `hosted`, `message`,
  `result`, `Room`.
- `jig-protocol-worker-agents`: a worker's agents part, the hand-out
  routing over smith's codecs, and program sources' commands.
- Kits: `jig-test-worker` (the reference worker root),
  `jig-test-service`, `jig-fake-workers` (scripted hosts).
- Worlds: `jig/tests/host` (the hub, scripted around it),
  `jig/tests/engine-workers`, `jig-channel-world` (orders under load).

## Contracts

None of its own: the host contract's wire forms are the channel area's
contracts, and the code and its tests hold the rest.

## Open questions

- Whether a delegated task's text streams to its conversation.
- Reasoning as it streams: wired, but smith has no producer.
- Fairness for the engine's own slots on the engine's loop.
- Saving periodically, so a dying worker loses less.
- A grace for failed dials before a worker's first channel.
- A workspace for the engine's own slots on one person's machine.
- Containing a run from the programs directory, for several people's
  logins on one worker.
- Whether a failed login check withholds only its holder's runs.
- Agents other than smith on the host contract: not wanted yet.
- Whether a root with its own charter shares jig's answered calls and
  start messages; default: it keeps its own.
- A rendering allowance, so a message admitted at its bound fits a run.
- Unbuilt work: [`unbuilt.md`](unbuilt.md).
