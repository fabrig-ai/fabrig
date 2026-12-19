Contract: how jig's store names each value's layout, its registry, the jobs it runs at open and what a build does with layouts another build wrote; old stores, checkpoints and the previous and next releases of jig read and write them.

# The store: layouts and jobs

A registered value carries, at its head, an id into the store's registry
of layouts in place of its family's version. Every open checks that each
layout the store holds converts to the binary's; each value is converted
as it is read and written at the binary's layout; while the store
serves, each value at another layout is put again (settling). A change
no plan derives is its owner's written job. The layouts and plans are
skein's codec's
([`skein/docs/design/data/codec/README.md`](../../../../../skein/docs/design/data/codec/README.md)).
`jig-protocol-store` builds it: `registry.rs` and `registry/` (rows,
texts, the check, settling, rehearsal), `jobs.rs` and `jobs/`,
`upgrade/sets.rs` (`KeptFamily`, `ValueType`, `Retired`), with the
registry's family in
`jig/crates/jig-protocol-store-families/schema/registry-v1.schema`.

## What is registered

- **The map's families with value types:** jig's core, tasks, people,
  notes, accounts and settings families, and each family the
  application hands with value types. A family is registered where its
  owner set gives it value types. Its version stays, as every family's
  does ([`records.md`](records.md)).
- **Values held outside the map,** each a value type with no key range:
  the transcripts' frames' roots (the core's `TurnRecord` and smith's
  transcript `Turn`), the core's output log record `OutputRecord`, and
  the application's job spec root, which the tasks family's
  `JobSpec.bytes` holds. No census counts them, so every layout of
  theirs is held and none retires; nothing writes such a value again
  at an old layout.
- **Outside the registry:** the component's own rows (read before the
  registry, or holding it), the openings' family and the secrets'
  store's families. They stay at their versions.
- **Held records** of any family the binary holds a text of are part of
  their holder's layout: a core projection that holds a tasks
  `PhaseRecord` changes layout when `PhaseRecord` does, and is converted
  with it. A held record's head stays its family's version.
- **What lies outside every registered range** (the installation's
  identifier at `01 04 03`, an application's rows no family of its
  names) is passed through as it is.

## Value types

Each registered family's `KeptFamily` names the text its binary's code
was made from (`current`), its value types and its retired ones. A
`ValueType` has a number within its family, stable and never reused; a
root declaration of `current`; a variant, for a broad root its keys tell
apart; and the key ranges that hold it.

- **One per kind of value its keys tell apart;** a family whose roots
  are records of their own has one per root. A broad root whose keys do
  not tell its variants apart is one value type without a variant (the
  settings' `ApplicationState`; the tasks' live and ended tasks, whose
  keys hold a task written before talk beside one written since). A
  range never holds two roots that only the values' bytes tell apart.
- **A rename keeps its value type:** its number names it in the
  registry's keys, so a declaration or variant renamed with `was` keeps
  it.
- **Checked where the set is admitted,** at every open, a failure
  refused `Set { owner }`: each number once in its family; each root a
  declaration of `current`, each variant given only where that root is
  broad; the ranges of all the family's types and retired types
  ordered, disjoint and together exactly the family's keys; a family
  with types whose `current` does not parse, is not in the map, or is
  not at the family's version; a `current` longer than a `Text` row
  holds (262,144 bytes).
- **Retired:** a value type the family's text no longer declares may be
  declared retired with the ranges that held it. Its ranges hold
  nothing: every open reads them and refuses a store where they hold a
  value (`OpenRefusal::Layout`, why `Retired`), and a put to one fails
  the commit. None is declared now. Numbers never given again: the
  tasks family's 10 (its milestones, `01 01 0a`, which its keys leave
  out) and the application's own it names so.

## The registry

The component's family `jig-store-registry`, version 1, outside the
registry itself, its rows at the keys [`keys.md`](keys.md) gives:

- **`Layout`** at `00 06 <family> <number> <id>`: a layout of a value
  type, by its id within the value type; its root and variant, its
  fingerprint, its family's text by digest and the texts of the
  families it holds, by digest.
- **`Text`** at `00 07 <digest>`: a schema text, by the SHA-256 of its
  bytes.
- **`Job`** at `00 08 <owner> <name>`: a job done, holding the number of
  the commit that ended it.
- **`Order`** at `00 0e <family> <number>`: the fingerprints a value
  type's values have been at, in the order the store first held them,
  the oldest first, at most 64.

Rules:

- **Every layout a value may be at has its row,** and every text a row
  names has its own: a value is never written at a layout the registry
  lacks, and a layout's row goes only when no value holds it. A text
  goes with the last layout naming it.
- **Ids** are `u16`s within a value type. An empty store's first commit
  registers each value type at its family's version as its id, so its
  heads are its families' versions and the edges map nothing until a
  later binary moves a layout. A layout registered later takes one more
  than the greatest id its value type's rows hold; an id comes back
  only once its row is retired.
- **Read whole at every open,** by its current text.
- **`Order` was added at version 1:** a build before it reads no row at
  `00 0e` and keeps it as any key outside its ranges, so a store either
  build writes the other opens.

## Heads

- **In the map, a registered value's first two bytes are its layout's
  id** within its value type, big-endian. The generated code reads and
  writes its family's version there; the store maps one to the other at
  its edges, so no decoder changes.
- **Writing:** every put to a registered value type's key has its head
  replaced by the binary's id. A head that is not its family's version
  is a writer's fault, and the commit fails. A copy reads its source
  through the read edge and puts it through the write edge.
- **Reading:** every value passes one edge before anything decodes it
  (a page's rows, a point get, the restore's ended joins). A head that
  is the binary's id, or one whose plan keeps, has the family's version
  written in its place; one with another planned layout is converted by
  its plan into the binary's layout; a value the plan refuses, a head
  the registry lacks, or a value too short for a head is handed on as
  stored, for its decoder to refuse.
- **The deployment's header** is read through its registry plan before
  the registry's writes, so the open can check its commit number.
- **Until the registry's rows are committed,** neither edge maps
  anything.
- **The census counts the stored head:** per keyspace, values per
  layout id.

## At open

- **A store with no registry:** a store holding values and no `Layout`
  row is refused before anything is written, `OlderBuild` with why
  `Unregistered`, after the floor's check. A store whose binary's sets
  register nothing keeps no `Layout` row and is not refused for it.
- **The binary's layouts:** for each value type, its layout in
  `current` with the binary's texts of the families it holds. The row of
  that fingerprint gives the binary's id; with none, a new row at the
  next id, with its texts' rows.
- **The check,** at every open, before anything is written: each layout
  the registry holds is planned to its value type's binary layout, from
  its row's texts and its root and variant. An older layout of a map
  value type is planned in Read mode, a later one in Keep mode; an older
  layout of a value held outside the map is planned by derivation, a
  later one in Read mode. A layout with no plan is refused unless a
  written job of the binary converts from it, or the census counts no
  value at its id in every keyspace its ranges reach (then it retires).
  The refusal, `OpenRefusal::Layout`, names the family, the value type
  (number, root, variant), the id, why (`Underived`, a missing or
  unparsable text, `Undeclared`, `Retired`, `Unkept` or `Unread`) and
  the census's count at that id, or that it cannot tell.
- **Values a plan may refuse are checked:** for a map value type whose
  plan may refuse a value (`Plan::refuses`), at a layout the census
  cannot show empty and no written job takes, the open walks its ranges
  a page at a time, converting each value and writing nothing. Any
  refused, it is refused `OpenRefusal::Layout` at the first such layout
  in the registry's key order, `Unkept` for a later layout and `Unread`
  for an older one, with the count refused and the first refusal's
  kind, declaration and part. A rehearsal makes the same check.
- **Retirement:** a layout that is not its value type's binary layout
  and that no value holds, or a retired value type's row whose ranges
  hold nothing, has its row erased by the next open that writes, with
  each text no other row names. No open writes for retirement alone. A
  retired layout keeps its place in its value type's order.
- **When the open writes:** when a binary layout is not registered, a
  value type's order has no row or lacks the binary's layout, or a job
  is pending. It then writes in a new generation made by links
  ([`opening.md`](opening.md)): first the registry's commit (the new
  layouts, the orders and the retirements), then the jobs. An open with
  none of these writes nothing and opens the store in place.

## Later layouts

A build started over a store a later build has committed to finds
layouts it never had. A plan has no notion of older or newer, so the
store keeps which way each layout lies.

- **A layout is later** than the binary's where its fingerprint comes
  after the binary layout's in its value type's order; every other is
  older.
- **The order is written** in the registry's commit: a value type with
  no order row takes its rows' fingerprints in their ids' order, then
  the binary's; an order lacking the binary's layout has it appended,
  its oldest dropped past 64. An order holding the binary's layout stays
  as it is, so a build going back writes no order, and the later build,
  started again, finds the earlier one's layouts older than its own.
- **Keep mode** drops what the binary lacks only at its default or where
  the later text marks it `droppable`, so the binary puts back what it
  read without losing what the later build committed. A later layout
  with no plan, or whose values the binary can't keep, refuses the open;
  the previous generation, or a checkpoint taken before the later build
  started, is the way back.
- **Why an order:** a layout's id is not its age, since a retired
  layout's id comes back; nor is a text's content, since a field the
  binary lacks is one it dropped or one a later build added. Turned
  down: a mark written by the newer build past its first commit, which a
  start of the older build without it would miss.

## Jobs

A job is an owner's walk over ranges of the map, run once per store by
the open, after the registry's commit and before the root starts.

- **Its identity** is its owner and its name, at most 64 bytes, stable
  and never reused. A store keeps a `Job` row per job done, so a binary
  that still declares a job a store has run does not run it again.
- **Declared** by each owner set, in the order they run, with the
  ranges its pages walk, a written job's conversion (`Converts`: a
  registered family, a value type and `One(fingerprint)` or
  `Unplanned`) and the names of what its answers count. Checked where
  the set is admitted.
- **Pending** is a job of the binary's sets with no row. **Done** is the
  commit that ends it, which writes its row; a job is done once per
  store, whatever binaries come after. An empty store's first commit
  writes a row for every job its binary declares, so none ever runs
  over it.
- **Order:** owners upstream first (skein, smith, jig, the application),
  and within a set its own; each runs to its end before the next.
- **Within one start** a job's progress is in memory, never a row: a
  start that fails before its switch leaves its new generation a stray,
  and the next start runs its jobs again from their first page. A job's
  owner therefore makes no effect beyond the store.
- **jig's jobs,** in order: `escalation-deciders` (types the decider of
  each escalation a live task holds as left held: a rejection whose
  number names a live ancestor of its held task is that task's, any
  other a person's), `ended-work-by-project` and
  `ended-tracked-by-project` (write those indexes for tasks already
  ended, from their summaries, leaving out the tasks a `forgotten`
  retention row names). Retired jobs' done rows stay, inert, and their names are never
  given again: `milestones`, `live-task-parts`, `projection-parts`,
  `charter-versions`, `retention-rows`, `retention-proposals`,
  `settle-layouts`, `ended-talk` and `task-logs`.

## Written changes

A change no plan derives (a field computed from others, a type changed
in meaning), or one whose plan refuses a value the store holds, is its
owner's written converter, the function its engine calls for a sent
value of that type, run over the store by a written job:

- **`One`** converts a layout named by its fingerprint; **`Unplanned`**
  each layout of its value type the registry holds, other than the
  binary's, whose plan is underived or may refuse a value.
- **Its pages** hold only values whose head is one of its layouts, as
  stored, unconverted; it walks its ranges once per layout, each page
  carrying its layout's root, variant and texts. Its owner puts what
  the converter writes at the same key; a value the converter refuses is
  the job's refusal.
- **The open's check** takes its layouts as converted (`One`'s pending
  or done, `Unplanned`'s while pending). Once done, no value holds them
  and the next writing open retires them. A layout a later change leaves
  unplanned is refused unless a job of its own converts it.

## A job's spec

A job task's spec, the tasks family's `JobSpec`, keeps the application's
bytes, a value of the application's spec root with no head of its own,
and `layout`, the registry's id of that root's layout.

- **Declared** by the application's owner set: at most one family of
  all the sets sets `job_spec` (its root, a record of its `current`, and
  its value type's number); that family has no keys, frames or value
  types. A store with none declared writes no `layout` and converts
  nothing.
- **Written at every put** with the binary's id, whatever the domain
  handed it; a spec is never rewritten for its own sake.
- **None reads as the family's version,** the id at which the first open
  that registers the value type writes the binary's layout: the build
  before the first that declares a spec must write the same layout.
- **Converted as read,** in the store's decode of a task record, after
  the record's own conversion, at every read; the spec's bound is judged
  on the converted bytes. An id with no row, or a value its plan
  refuses, is handed on as stored, for the application's worker to
  refuse: a spec is never a reason to refuse a task.
- **Changed by derived edits alone:** a field added with its default,
  dropped with its tombstone or marked `droppable`, a part renamed with
  `was`. A change no plan derives would refuse every open of a store
  that ever held the old layout.
- **Why converted, not made again:** conversion is the rule every stored
  value follows; a spec made again from its procedure is not the job
  that was admitted; and not every job has a procedure.

## Settling

While the store serves, each map value of a registered value type,
outside the task logs, whose head is a planned layout other than the
binary's, is put again at the binary's layout.

- **One walk per start,** in memory, from the first value type in the
  registry's key order holding a value that settles, a page at a time.
- **It rides the root's commits:** after the root's writes, at most 32
  settled values a commit, within the commit's bounds. A key the commit
  writes, or any commit since the page was read wrote, is dropped from
  the page: the root's write stands. It makes no commit of its own, so
  an idle store settles nothing.
- **A layout emptied** by the walk is retired in the next commit it
  rides, its order place kept. A layout one of whose values the plan
  refused stays.
- **What does not settle:** the frames, the task logs' values, a written
  job's layouts, the specs, and every family outside the registry.
