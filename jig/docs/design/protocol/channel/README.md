# jig's channel

## Purpose

The link between an engine and each of its workers: one framed channel
per worker, which the worker dials and keeps open, carrying the hub's
link vocabulary both ways (the [hosts' map](../../domain/hosts/README.md))
as records generated from one schema. It serves the engine's fleet and
each worker's hub, and lets an engine and workers of different builds
work together through a redeploy.

## Ideas

- **skein's channel underneath:** framing, the opening that agrees a
  version, each side's largest bodies, unknown kinds skipped, pings and
  measured writes are skein's; jig gives it a magic, one frozen version
  and its kinds.
- **The opening authenticates and states.** The worker's credential
  carries its name, secret, wires (each by name, layout and text), its
  output room and what it opens for: a link, or its figures alone. The
  engine checks them in a fixed order and refuses with jig's reasons.
- **Layouts, not versions.** Each wire's version is frozen; the engine
  converts every frame and part between its layout and the worker's by
  plans derived at the opening; the worker never converts.
- **The domains own reliability; the channel adds the rest.** Fencing,
  acknowledgements and resending after a hello are the fleet's and the
  hub's; the channel adds authentication, layouts, liveness and, on the
  worker, dialling, redialling and the grace's clock.
- **What isn't jig's crosses as bytes:** smith's charter, turns, call
  names and results, and the application's parts, each decoded by its
  owner's protocol layer, never by jig's components.
- **Credentials travel beside the domains:** domains name a grant by
  number and generation; each side's component fills its value in or
  takes it out from its protocol layer's tables.
- **A program's login stays on its worker;** the engine names program
  sources, the worker reports each login.
- **The room is the stream's:** every frame a side sends fits the room
  its stream grants at once, checked when its component is made, but
  the engine's assignments and jobs: an assignment is fitted first, and
  a start still past the room is answered refused by the engine.

## Invariants

- The engine never connects to a worker; one link channel per worker
  name, a newer one replacing the older.
- The engine's domain hears a channel only with its hello, and nothing
  before it.
- An unknown name, a withdrawn one and a wrong secret are one refusal,
  *not admitted*.
- Every frame on a channel is at the worker's layout; a kind one side
  lacks is never sent to it.
- A start that cannot be sent fails its run, never the link.
- A link silent for its silence deadline, or whose output stays queued
  past its stall deadline, is lost, and each side tells once why each
  connection ended.
- Facts go only while the output queue leaves room for everything else.
- A worker's stop bound is strictly shorter than the engine's grace, or
  its hello is refused.
- No domain or root holds a credential's value.

## Edges

- **The hub** (`jig-domain-host`) speaks the link vocabulary the worker's
  link translates; **the fleet** (the [engine's map](../../domain/engine/README.md))
  hears the engine's side through the engine's root.
- **The application's protocol layers** make the streams (plaintext or
  in-process today; TLS between hosts is unbuilt), give each
  component its room, tables and roots, decode their parts, keep
  openings, route written converters, and log what each side tells.
- **smith:** its charter, transcript and pieces wires, which the opening
  states; its host half takes grants' values on the worker.
- **The store** keeps the openings an engine heard, and the output and
  parts the engine keeps ([store's map](../store/README.md)).

## Decisions

- Dial from the worker: workers come and go; the engine listens.
- The engine converts, the worker doesn't: one place knows every build.
- Every wire's text in every credential, over a second exchange.
- Kinds a layout lacks are skipped per kind, not refused per channel,
  so new kinds need no new version.
- A refusal of a start for a layout or a version spends no try and moves
  the run to another channel.
- Committed calls are cut, never dropped, to fit a resumed start: the
  run is told of every call it made.
- Pause lives in the worker's hub, not its link: it outlives a link's
  loss and ends with the process.
- A restart said lengthens the worker's grace clock to the restart wait.

## In the code

- `jig-protocol-worker-wire`: the schema, `KINDS`, `Reason`, `Spoken`,
  `layouts` (plans, the kinds' table, gaps), `convert`, `sizes`, `fit`,
  `parts`, `Loss`.
- `jig-protocol-engine-workers`: the engine's component, the opening
  (`judge`, `Statement`), `translate`, `Unencoded`, and `host::Workers`.
- `jig-protocol-worker-link`: the worker's component, its relays, grace
  and backoff, and `translate`.
- `jig-domain-link`: the link values the hub, the fleet and both sides
  name; `jig-protocol-worker-agents` routes between smith's host half
  and the channel; `jig-protocol-charter` derives a run's identity.
- Worlds: `jig/tests/worker-wire` (records and layouts),
  `jig/tests/engine-workers` and `jig/tests/worker-link` (each component
  against a scripted peer), `jig/tests/channel` (both services joined,
  with `jig-channel-kit` and `jig-test-worker`'s agent processes);
  `jig-fake-workers` gives domain worlds scripted hosts.

## Contracts

- [`wires.md`](wires.md): the opening, its credential, checks, reasons,
  wires, kinds' table and terms.
- [`records.md`](records.md): what each record means, names, order,
  grants, bytes of other owners, jobs, parts, output, figures, pause and
  restart.
- [`layouts.md`](layouts.md): converting between two builds' layouts,
  and its refusals.
- Schema:
  [`worker-wire-v22.schema`](../../../../crates/jig-protocol-worker-wire/schema/worker-wire-v22.schema).

## Open questions

- Transient grant values in the channel world's stories outside the
  fuzzy set: check at every root step, or keep the focused checks.
- A worker's name in views, crossing in the hello.
- A transcript of many megabytes streamed as records after its
  assignment.
- A count of dropped facts crossing for the deployment's document.
- The liveness timings, starting values to tune on real networks.
- Ping and silence taken live, once a worker can state a new stop bound
  without a new opening.
- A pause kept across a worker's restart.
- A worker back as a new process proving its unlisted runs gone.
- A run's checks' output sent as output records; processes side by side.
- A plan's cost on a hot path, unmeasured.
- `smith-pieces` converted, once the store keeps the pieces' layout;
  clients converted the same way.
- Names compared at the opening, so a swap of same-shaped kinds shows.
- Wire texts sent only where the engine lacks the layout.
- Unbuilt work and the questions awaiting the user:
  [`unbuilt.md`](unbuilt.md).
