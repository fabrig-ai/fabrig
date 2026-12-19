# The store

## Purpose

What lies beneath the engine's store vocabulary: every record jig's core
and its children keep, and the application's, held durable in the
engine's own process. It serves the root's commits, the restart's
loads, parties' reads and single gets; keeps turns, history and job
output in task logs and files; keeps secrets apart; and opens, upgrades,
checkpoints and restores the deployment's directory across releases.

## Ideas

- **skein-kv, embedded:** two skein-kv stores, the map and the secrets'
  store, owned by one step-code component; keys and values are bytes in
  memory, made durable by a log and snapshots. No store process, no
  wire, no SQL: the engine is the only client.
- **Two owners of records, one commit:** jig's records reach the
  component typed and it encodes them; the application's arrive as
  bytes under its own tag. One decision is one commit, whoever's records
  it holds.
- **Keys sort as the domain's do,** an owner tag, then a family; each
  range the domain asks maps to a short fixed list of intervals.
- **Records from schemas:** a generated codec per family, its version
  frozen; a format row names the versions and owners' levels, a floor
  row the oldest store a build serves.
- **Values name their layout:** a registered value's head is an id in
  the store's registry; the open checks every held layout converts to
  the binary's, each value converts as read, and settling puts it back
  at the binary's. A change no plan derives is its owner's written job.
- **Generations:** the maps live in numbered generations, `active`
  naming one. An open that must write first upgrades a copy made by
  links, checks it, and switches by one durable rename once the root
  has restored from it.
- **Hot and cold parts:** records written on most decisions keep what
  an act rarely changes in a row apart, so a write puts what changed.
- **Loads in the asking step:** pages are served from memory with an
  exclusive cursor, bounded by bytes and rows; only turns, task logs
  and job output take io.
- **History in task logs:** per task a history log, a turns log and an
  output log, each appended and synced before the commit that records
  its extent, read through a view, dropped whole.
- **Checkpoints and restores:** a deployment's state at one commit,
  mostly hard links; a restore stages a generation and rolls an intent
  forward.
- **Growth is bounded** by the domain's retention, by retention class
  and horizon, and by refusing new work above the map's fill mark; a
  census per keyspace shows where it grows.

## Invariants

- The root's commit n is skein-kv's commit n; the deployment's header
  names the last, and an open whose recovered last commit differs
  refuses. A failed or refused commit stops the engine.
- A turn, a history record and an output record are durable before the
  commit that names them; reads see only what is durable.
- `active` names a generation only once it is whole; after any cut the
  next start opens one whole generation, and a restore leaves the old
  maps with the old transcripts or the new with the new.
- Every refusal at open comes before anything is written but skein-kv's
  recovery. No binary moves a level; a format outside the registry is
  fixed at its version.
- Every layout a value may be at has its registry row; a value at a
  layout no plan reaches refuses the open unless a written job takes it.
- The map and a task log never hold one key.
- A secret is kept, durable, before it is used, lent or granted; the
  domain names secrets by number and never holds one.

## Edges

- **Reads:** skein-kv and skein-io (three file drivers for the store,
  the secrets and transcripts, and a lane for checkpoints), skein's
  codec and layouts, the core's vocabulary (keys, records, ranges,
  reads), and smith's transcript layout for turns' bytes.
- **Read by:** the application's root through the protocol layer's
  routing; the accounts' and clients' components for secrets; the
  shell, which hands owner sets, limits and its build name and hosts
  the drivers (`host`); the application's store crate for its keys,
  codecs and jobs. See the protocol layer's map,
  [`../README.md`](../README.md), and the engine's,
  [`../../domain/engine/README.md`](../../domain/engine/README.md).

## Decisions

- An embedded skein-kv over a database server: one process, its memory
  the map, loads answered in the step that asks.
- Keys written out by hand over generated encoders: generated values'
  length prefixes do not sort.
- Frozen family versions with layouts, defaults and written jobs over
  version bumps and patches: an upgrade rewrites nothing a plan derives.
- Converting values as read over rewriting at upgrade: frames, logs and
  job specs are never written again, and transcripts are most of a
  store.
- A copy by links over upgrading in place: a cut leaves the old
  generation untouched, and going back is a rename until the new one
  commits.
- An order of layouts over a newer build's mark: a build going back must
  tell a field it dropped from one a later build added.
- Task logs over history rows in the map: the map holds state, and a
  task's history goes whole.
- Secrets in a second private store over fields in the map: the map, its
  snapshots and logs hold no secret.
- The real store in every domain world over a fake: every story runs the
  real keys, codecs, paging and joins; the store's own world crashes it
  on skein's simulated disk.

## In the code

- `jig-protocol-store`: the component, `Store`, its boundary (`Request`,
  `Event`, `Write`, `OpenRefusal`), keys, commits, reads and the view,
  the registry and jobs, generations and upgrades, checkpoints and
  restores, transcripts, task logs, secrets, the census, `sizes` and
  `host`; owner sets `SKEIN_SET`, `SMITH_SET`, `JIG_STORE_SET`.
- `jig-protocol-store-records`: jig's records to the generated families
  and back, re-exported as the component's `codec`.
- `jig-protocol-store-core`, `-tasks`, `-people`, `-settings`,
  `-families` and `jig-protocol-accounts-codec`: generated codecs.
- Tests: `jig/tests/store` (the store's world), `jig/tests/store-codecs`;
  kits `jig-protocol-store-kit`, `jig-test-store`, `jig-test-store-files`,
  `jig-test-store-codec`, `jig-test-layouts`, `jig-fake-store`.

## Contracts

- [`keys.md`](keys.md): key encoding, owner tags, every family's prefix.
- [`records.md`](records.md): families and versions, the format, floor,
  wires and openings rows, parts, summaries, retention rows.
- [`layouts.md`](layouts.md): the registry, heads, the check at open,
  later layouts, jobs, job specs, settling.
- [`opening.md`](opening.md): the deployment's directory, generations,
  upgrades, going back, owner sets, commit numbers.
- [`checkpoints.md`](checkpoints.md): checkpoints and restores on disk.
- [`logs.md`](logs.md): history, turns and output logs.
- [`transcripts.md`](transcripts.md): transcript files and frames.
- [`secrets.md`](secrets.md): the secrets' store and its rules.
- Schemas: `jig/crates/jig-protocol-store-core/schema/core-v6.schema`,
  `jig-protocol-store-tasks/schema/tasks-v13.schema`,
  `jig-protocol-store-people/schema/people-v17.schema`,
  `jig-protocol-store-settings/schema/settings-v3.schema`,
  `jig-protocol-store-families/schema/` (component-v3, openings-v3,
  registry-v1, notes-v1, accounts-v2, secrets-v1),
  `jig-protocol-accounts-codec/schema/moved-v1.schema`, and the maps
  in `jig-protocol-store-records/schema/` and
  `jig-protocol-store/schema/`.

## Open questions

- Values on disk with keys alone in memory, should a deployment outgrow
  its map after retention.
- Search over tasks, notes and transcripts.
- Unbuilt work and the questions awaiting the user:
  [`unbuilt.md`](unbuilt.md).
