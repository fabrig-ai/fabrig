# A job's spec across layouts

Provisional, 2026-12-02. How the store keeps a job task's spec, the
application's bytes, across a change of the application's layout of it:
the spec names, beside its bytes, the layout it was written at, the
store's registry keeps that layout's text, and the store converts the
spec to the binary's layout as it reads it, as it converts every value it
keeps (`layouts.md`). So a job made by one build runs on the next
build's workers, whatever changed in the spec's layout between them.
What the application puts in a spec, and how the engine converts it
from its own layout to a worker's, are the application's and the
channel's (`../channel/layouts.md`, 2.1; temper's `protocol/wires.md`,
8).

## 1. In one page

- **A spec is the application's value jig keeps** (2): the tasks
  family's `JobSpec.bytes`, written by the application's codec when the
  job is made (`../../domain/tasks/lifecycle.md`, 3.1), and read by the
  application's worker. Its layout is the application's, not jig's: a
  change to it moves no layout of the tasks family.
- **Declared by its owner** (2): the application's owner set names the
  family and root that `JobSpec.bytes` holds (`opening-owners.md`, 1,
  `JobSpecRoot`). That root is a value type of the registry with no key
  range, as the frames' are (`layouts.md`, 1).
- **Its layout beside it** (3): `JobSpec.layout`, the registry's id of
  the spec's layout within that value type. Every put writes the
  binary's id.
- **Converted as it is read** (4): every read of a task record converts
  its spec from its layout to the binary's by the registry's plan,
  before anything decodes it, so the core, the engine and the channel
  only ever see the binary's layout.
- **Every layout held** (5): no census counts a spec's layout, so none
  retires, and the open plans each to the binary's, as it plans the
  frames' (`layouts.md`, 5.3). A change no plan derives is refused at
  the open.

## 2. What is kept

- **The part:** a job task's spec (`tasks-v13.schema`, `record JobSpec {
  bytes: bytes 262144 deadline: duration layout: option u16 = none
  worker: option u32 = none }`, `worker` the worker the job is for,
  jig's own, `../../domain/engine/fleet.md`, 2, a field added with its
  default, `layouts.md`, 5.6),
  wherever the tasks family keeps one: a task's `Spec.job`, and each
  record that holds a `Spec` (an amendment, a proposal, a phase's
  member, an ended task). Its `bytes` are a value of the application's
  `JobSpec` root, at a layout of the application's text, with no head
  of their own: the application's record is not `versioned`, and the
  channel carries the bytes as they are (`../channel/layouts.md`, 2.1).
- **Declared by the application:** its owner set (`opening-owners.md`,
  1) gives one family whose `job_spec` is set: the family's name and
  `current` text, the declaration `JobSpec.bytes` holds, and the value
  type's number in the registry's keys. The family has no `keys`, no
  `frames` and no `types`: none of its records is a map's. temper's is
  `temper-worker-wire`, root `JobSpec` (temper's `protocol/floor.md`, 3).
- **Checked at admission,** beside `opening-owners.md`, 1's checks, a
  failure refused `Set { owner }`: at most one family of all the sets
  sets `job_spec`, in the application's set; that family has no keys,
  frames or value types; its `current` parses; its root is a record of
  `current` (`Schema::root`), not an enumeration's variant.
- **A store with none declared** (a set with no application, jig's
  tests' sets) keeps specs as they are: it writes no `layout` and
  converts nothing, as before this design.

## 3. Its layout beside it

- **The id,** a `u16` within the value type, as a map value's head is
  (`layouts.md`, 3 and 4): a row of the registry, `00 06 <family>
  <number> <id>`, gives its fingerprint and its family's text.
- **Written at every put:** the store's write of a task record sets
  each spec's `layout` to the binary's id of the value type, whatever
  the domain handed it, since the domain only ever holds a spec at the
  binary's layout (4). A spec is never rewritten for its own sake: it
  takes the binary's id at the task's next put.
- **None, read as the family's version:** a spec written before the
  field, or by a store with none declared, has no `layout`. It is read
  at the id equal to the family's version: the id at which the first
  open that registers the value type writes the binary's layout
  (`layouts.md`, 5.1 and 5.2), as a frame written before the registry
  names its family's version (`transcripts.md`, 6). So the first build
  that declares the spec takes every spec written before it to be at
  its own layout: the build before it must write the same `JobSpec`
  layout (temper's `protocol/wires.md`, 8).
- **Why an id beside the bytes, not a head inside them:** the
  application's bytes are what its worker decodes and its channel
  converts, so the store adds nothing to them; and an id names a layout
  the way every other value's head does, through the registry's rows.

## 4. Converted as read

- **Where:** in the store's decode of a task record into the core's
  vocabulary, after the read edge has converted the record itself to
  the binary's layout of the tasks family (`layouts.md`, 4), for every
  record that holds a spec, at every read: the restart's live tasks,
  a point get, a page's rows, an ended task's join. Nothing past the
  store sees another layout of a spec. The rehearsal, which decodes
  records as generic values of their layouts' texts
  (`opening-rehearsal.md`, 1), reads a spec as the bytes it is.
- **How,** as a frame's turn is (`transcripts.md`, 6):
  - an id that is the binary's, or one whose plan keeps (skein's
    `data/codec/layouts.md`, 2), leaves the bytes as they are;
  - another planned id is converted by its plan into the binary's
    layout, and the spec's bound (the tasks codec's `job_spec_bytes`)
    is judged on the converted bytes;
  - an id the registry has no row for, or a value its plan refuses
    (`Misconverted`), is handed on as it was stored, for the
    application's worker to refuse as it refuses any spec that does not
    decode (temper's `domain/worker/jobs.md`, 3). The record itself
    still reads: a spec is never a reason to refuse a task.
- **Its workspace:** one of its own, fitted at open to the value
  type's plans as the read edge's is (`layouts.md`, 7), its buffer
  grown to the converted spec's size, at most the field's bound of
  262,144 bytes.
- **Not the channel's:** the engine converts what it sends from its
  own layout to a worker's (`../channel/layouts.md`, 4.1), and a spec
  reaches it at the engine's own, so a job made by the build before
  goes to a worker of either build as any spec does.

## 5. At open

- **Registered** (`layouts.md`, 5.2): the declared root's layout in
  `current`, computed with no held text (the application's `JobSpec`
  holds none), is the binary's layout of the value type; with no row of
  that fingerprint, a new row at the next id, the first at the family's
  version (3).
- **Planned:** every row of the value type, as a frames' value type's
  (`layouts.md`, 5.3): an older layout by `Plan::derive`, a later one in
  Read mode (`layouts.md`, 5.6); a layout with no plan refuses the open
  with `OpenRefusal::Layout`, naming the family, the value type and the
  id, the census's count unknown. The rehearsal checks the same
  (`opening-rehearsal.md`, 1).
- **Never retired, never settled:** a spec's layout lies inside a task
  record, where no census reads (`growth.md`, 1.3), so every row is
  held, and settling, which walks heads, puts no spec again
  (`settling.md`). A task's next put writes its spec at the binary's.
- **So the application changes its spec by derived edits alone:** a
  field added with its default, a field dropped with its tombstone or
  marked `droppable`, a part renamed with `was` (skein's
  `data/codec/layouts.md`, 2). A change no plan derives would refuse
  every open of a store that ever held the old layout; it is a new
  field instead. No code is kept for any older layout: the plans are
  derived from the texts the registry keeps.

## 6. Why converted, not made again

The alternative was to make a spec at another layout again, from its
procedure, when the job is claimed. Conversion was taken:

- **It is the rule every stored value follows,** from texts the
  registry already keeps, with no new step in the domain.
- **A spec made again is not the job that was made:** the procedure
  reads its state at the claim, so a landing's members and heads, or a
  close's request, may have moved since the job was admitted and
  counted.
- **Not every job has a procedure:** a job a person or an agent made
  has nothing to make it again.
- **Turned down too:** converting at the assignment, in the workers
  component, which would carry the spec's layout and its text through
  the core, the link and the service, and leave every other reader of
  a kept spec at the old layout; and keeping only the last start's
  texts in the wires' row (`records.md`, 3), which a restart of the new
  build would lose while a spec at them still lived.

## 7. Bounds

- **In memory:** the value type's rows and texts, read at every open
  with the registry's (`layouts.md`, 3), one row and one text (the
  family's whole text, about 6 KB for temper's) for each layout of the
  spec the store has held; and the workspace and buffer of 4.
- **Per read:** one pass per spec at another layout; none at the
  binary's.

## 8. Tests

Focused and fuzzy alone, in `jig-protocol-store`'s tests, over a fixture
family of `jig-test-layouts` standing for the application's spec, with
a current text and two derived ones: one lacking a field the current
text has with a default, one with a `droppable` field the current text
lacks. Each fails before the design is built:

- a live task and an ended task whose specs were written at each
  derived layout read back at the current layout, through the restart's
  page, a point get and a page of ended tasks; a spec at the binary's
  layout is unchanged;
- a spec with no `layout` reads at the id of the family's version, and
  the first open with the declaration registers the binary's layout
  there;
- every put writes the binary's id; a set with none declared writes no
  `layout` and converts nothing;
- a spec at an id the registry lacks, and one its plan refuses, reads
  back as it was stored, and its task reads;
- an older layout of the spec with no plan refuses the open, naming the
  value type; a later one is read in Read mode;
- each admission refusal of 2.

temper's story through its engine is temper's (`protocol/wires.md`, 11).

## 9. Open questions

- **Other application values jig keeps as bytes** (what a run left, its
  saved resources, an answer's bytes): each would join the same way, a
  root its owner set names and a layout beside its bytes. None is
  declared now: no build reads one of them at another layout yet.
- **Retiring a spec's layout:** a census of the specs' ids, taken from
  the task records, would let a layout no spec names retire, and an
  underived change be made once no spec holds the old layout. Default:
  none, as the frames' none.
