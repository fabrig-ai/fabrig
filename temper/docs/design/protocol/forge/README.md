# The forge's protocol layer

## Purpose

How the engine reaches a forge, Forgejo or GitHub, on skein's forge kit
(`skein/docs/design/forge/README.md`): what temper's routing hands the
kit's forge component and setup host, how a forge's records become its
access, and what the kit leaves to temper. It serves the forge connector
(`../../domain/forge/README.md`), which owns the forge client, and the
setup (`../setup/README.md`), whose plans run in the engine.

## Ideas

- **The kit is skein's, owned by temper.** `skein-forge-connection` (the
  forge component) and `skein-forge-setup`'s host run as children of the
  engine's protocol layer; `skein-forge-client` is owned by the forge
  connector. Dialects, call plans, deliveries, the setup's plans and the
  fakes are skein's; temper holds its values and its routing.
- **Translation only, no retries.** Each call is answered by exactly one
  answer or error, a few HTTP exchanges on one connection, sent once.
  Its answer reports its cost, its free `304`s and the forge's rate, so
  the client's budget charges what the forge served.
- **The routing hands every value.** The component reads no file: each
  forge's number, kind, API address and transport, access and job-log
  origins, the webhooks' listener, the limits, and temper's own word
  `temper` and user agent `temper/0.0.0`. The routing carries and
  decides nothing.
- **A forge is a record, made at runtime and removable.** `SetUp` and
  `Connect` make it, numbered next and never reused; no forge is
  configured. Its credentials are rows in jig's secrets' store, loaded
  once at start into its access, or handed over by `Request::Connect`
  once a setup run has kept them.
- **A forge's connection, as the root sees it:** not connected, not set
  up, setting up, set up failed, connecting, connected, stopped, ended.
  Only connected serves calls; every other state answers `NotConnected`
  at cost 0. The state is in memory, rebuilt at each start from the
  records and the events.
- **Webhooks for latency, polling for liveness.** Forgejo's deliveries
  reach a loopback listener as hints; a GitHub App's deliveries are read
  from its log every `log_poll`. Neither decides anything: polling finds
  what a delivery lost.
- **GitHub's installations and git's tokens come up as events.** The
  routing keeps the accepted installations in the forge's records, and
  makes each token the component mints a new generation of the forge's
  git identity, its value kept before jig's core hears of it.
- **GitHub's names are resolved while serving, never before,** and only
  once a kept forge needs them: its API host first, then each results
  host a job log's redirect names, one lookup a pass. A job log's
  redirect is followed only to its forge's origins: GitHub's results
  family when the machine names no GitHub, or origins the runtime lists.
- **The box's link.** Under the box alone, the routing carries the forge
  domain's set-up and removal asks to the box's pipe and its lines back
  to the root; it decides nothing and keeps nothing.

## Invariants

- A forge's credential is the component's alone: never granted to a
  worker, never in the main store, and its first exchange checks it
  stands for the forge's user.
- A forge whose start fails for good (another user, a refused
  credential, a lasting `4xx`) stops alone; the engine and every other
  forge run on.
- A removed forge is ended in one decision: no call served, its access
  dropped, its secret rows erased one after another, each durable
  before the next, and its box group asked away. An ended forge stays
  ended until its record is erased.
- The engine writes into a forge only to make an effect, and writes
  nothing there but keys' markers.
- Generations of a git identity strictly increase; each value is kept
  before `Event::Credential`. Every start begins at generation 1.
- A GitHub delivery's guid lives in memory only; a forge's first start
  in a process reads nothing back, and the client reads afresh instead.
- No test calls github.com: GitHub's dialect runs against skein's fake.
- One pinned patch release of Forgejo v17.0 is served (skein's pin).

## Edges

- **The forge connector** sends `Request::Forge` and takes `Answered`,
  hints and each forge's connection; it gives the writer at each
  `Connected` and keeps it as a record.
- **The setup coordinator** (`temper-engine-domain-forge-setup`) decides
  which plan runs and what follows each `Done` or `Stop`; the routing
  builds its facts and carries out its requests.
- **jig** keeps the secrets' store under temper's tag and carries pasted
  values by number and digest; its accounts hold each forge's git
  identity.
- **Configuration** gives `application.webhooks`, the GitHub place,
  `forges.log_origins` and the limits (`../configuration/README.md`).
- **The box** (`../setup/README.md`) runs owned and fake forges; its
  pipe's lines are its own contract.
- **Clients** read each forge's row: its state, a failed step, the latest
  refused log origin.

## Decisions

- Records at runtime, not configured forges: a person adds and removes
  forges without a restart.
- Hints, never truth: Forgejo does not resend, so polling stays whole.
- GitHub's log read, not deliveries received: no address GitHub must
  reach, no secret kept.
- No guid kept across starts: keeping it would write the store at each
  delivery.
- Results hosts followed by family, not by list: GitHub picks and grows
  them.
- Generation 1 at each start: safe while no worker outlives its engine.
- Re-run what the runner broke, repair what the change broke: a job
  whose set-up or completion failed, or that failed with no step
  failed, is re-run at most `reruns` times at a head, counted by the
  forge's attempts.

## In the code

- `temper-engine-service-component`: the routing; `forge` (records,
  tokens, GitHub's names and origins, a removal), `setup` (the host and
  its runs), `route/box_link`.
- `temper-protocol-records-forge`: a forge's rows into its access.
- `temper-engine-domain-forge-setup`: the setup coordinator.
- `temper-engine-service-vocabulary`: `forge::configuration` (the user
  agent, limits).
- `temper-engine-domain-forge`: the connector; `change_ci` tells the
  runner's failures, `stall` a stall's reasons.
- Worlds: `temper/tests/engine/protocol-forge` (the component and the
  fake forge through bytes, costs counted), `temper/tests/engine/forge`.

## Contracts

- [`marks-and-webhooks.md`](marks-and-webhooks.md): keys' markers, the
  webhooks' listener and paths, and a GitHub App's hook.
- jig's secrets' records: `temper/crates/temper-protocol-records/schema/secrets-v1.schema`.

## Open questions

- Links beyond a box's sole owner: several members need their own
  account evidence; a pasted App's key alone identifies no person.
- That Forgejo's push workflow runs on exactly the head an update made,
  and that a merge after a base change lands in the new base: no
  conformance fact records either.
- A job log's origin beyond its kind's: none for now, and a lookup off
  the loop waits for skein's DNS client.
- A kept GitHub forge whose base ends in `/` keeps two `/` in its
  remotes until it is connected again.
- Unbuilt work and the questions awaiting the user: [`unbuilt.md`](unbuilt.md).
