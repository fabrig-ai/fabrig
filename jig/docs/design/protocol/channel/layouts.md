Contract: how an engine and a worker of two builds convert what crosses their channel between their layouts, and what each refuses; every engine of this and later builds, and the workers of earlier and later builds it meets, depend on it.

# The channel across layouts

How an engine and a worker talk when their layouts of a wire differ:
the engine converts what it receives from the worker's layout to its own
and what it sends from its own to the worker's, by plans skein's codec
derives from both sides' schema texts; the worker speaks its own layouts
alone. The opening that gives the engine the worker's texts, and checks
them, is [`wires.md`](wires.md)'s; the records are
[`records.md`](records.md)'s and
[`worker-wire-v22.schema`](../../../../crates/jig-protocol-worker-wire/schema/worker-wire-v22.schema)'s.

## In one page

- **The engine converts, the worker does not.** Every frame and every
  part of another owner's that crosses a channel is at the worker's
  layout on the wire. The worker, and the agent its build pins, know
  nothing of other builds.
- **A wire at the engine's layout converts nothing:** one build's parts
  meet only this case, and no text is parsed for it.
- **Otherwise a plan for each value type, in each direction it crosses:**
  Read from the worker's layout to the engine's, Keep from the engine's
  to the worker's, each skein's `Plan::between`.
- **Derived at the opening, kept by the worker's text,** so a fleet on
  one build derives once; one that does not derive refuses the opening
  by name.
- **Nested before outer:** a part of smith's or the application's is
  converted as its own value type, inside the jig record that carries
  it; the record is converted as its kind's enumeration.
- **What the worker's layout cannot keep is refused** before anything is
  written to the channel: an assignment or a job waits for another
  worker, spending no try; a record to a running attempt is discarded and
  its channel takes nothing more.
- **Written converters** are their owner's, for what no plan derives.

## What converts

### The value types

A plan is derived for each value type in each direction it crosses, and
no other:

| Wire | Value type | Worker to engine, Read | Engine to worker, Keep |
|---|---|---|---|
| `jig-worker-wire` | `FromWorker`, the declaration whole | every frame the worker sends | — |
| `jig-worker-wire` | `FromEngine`, the declaration whole | — | every frame the engine sends |
| `smith-charter` | `Charter` | — | `Assignment.charter` |
| `smith-charter` | `RunResult` | an ended run's outcome, `Ended.outcome` in an `Answer` | — |
| `smith-charter` | `Llm` | — | a `model given`'s record |
| `smith-transcript` | `Turn` | `Turn.body`, `Part.body` | each turn of `Assignment.transcript`, each body of `Assignment.parts` |
| the application's | each root's declaration (below) | `Left` (`Work.left`), `Saved` (`Work.saved`), `Preparation` (`Resource.resource`), `Guides` (`Guides.bytes`), `JobResult` (`JobFinished.result`), `Ask` (`Ask.bytes`) | `Items` (`Workspace.items`, in an assignment or a job), `JobSpec` (`Job.spec`), `Grant` (`ApplicationValue.secret`, at an assignment, a job, a `ReadList` and each renewal), `Answer` (`Asked.answer`'s bytes) |

- **A frame is its kind's enumeration's value:** its tag, one byte, then
  its body, converted by the plan of `FromWorker` or `FromEngine`
  planned whole, as a broad root without a variant. Where the layouts
  differ, the plan maps kinds by name, including kinds moved or renamed
  (`was`). A kind one side lacks is a variant only one side has: refused
  per value, never sent under another number.
- **No held texts:** jig's records carry the others' parts as `bytes`,
  which jig's plans copy as they are, held to their bounds; each part is
  converted by its own plan.
- **Not converted:**
  - the credential, laid out alike in every build (`wires.md`);
  - `smith-pieces`, a call's name and a delivery's evidence
    (`Call.name`, `Relayed.name`, `AnsweredCall.name`,
    `DeliveryAnswer.evidence`): the engine keeps them as bytes that name
    no layout, so they cross as written, and the opening requires the
    worker's layout of `smith-pieces` to be the engine's;
  - a part with no root, which crosses as is.

### The modes

- **Read, up:** what the engine receives is used as its own; what the
  worker's layout has and the engine's lacks is skipped, and what the
  engine's has alone takes its default, or the default from the worker's
  tombstone.
- **Keep, down:** what the engine sends must mean the same at the
  worker, which acts on it for the engine. What the engine's layout has
  and the worker's lacks is dropped only at the default the way back
  writes (from the engine's field or the worker's tombstone), or where
  the engine's text marks it `droppable`; anything else refuses the
  value.
- **Whichever build is newer,** the engine receives through Read plans
  and sends through Keep plans.

### The same layout

A wire whose stated layout, its family fingerprint, is the engine's own
converts nothing: its bytes cross as they are, no plan is made, and the
worker's text is not parsed. Swapping the names of kinds of one shape
leaves the layout unchanged, so nothing maps their tags: an old tag now
selects the other kind. A wire at another layout whose value types'
plans all keep converts by their heads alone.

## At the opening

- **For each wire whose layout differs,** in the engine's order, after
  the worker's name and secret:
  1. the worker's text is parsed by skein's step parser, within the
     credential's bound;
  2. its header names the wire's family, and its family fingerprint is
     the layout the worker stated;
  3. a plan is derived for each value type above, in each direction it
     crosses, from the worker's text to the engine's for Read and from
     the engine's to the worker's for Keep; where none derives, a
     written entry naming the value type and the worker's layout of it
     makes that direction's pass a written one.

  The first that fails refuses the opening with *wires*, its text as
  `wires.md` gives it, naming the wire, the value type, the direction and
  the change, so the operator knows which worker to drain and restart on
  the new build.
- **The worker's kinds' table** comes from its `jig-worker-wire` text,
  and the engine accepts the channel with it.
- **Kept by the worker's text:** the engine keeps, for each wire, the
  plans it derived from each worker text it met, the text compared byte
  for byte, at most `MAX_TEXTS`, 8, texts a wire; a new text at that
  bound displaces the least recently seen. A plan depends on its two
  texts, not their fingerprints alone.
- **Each channel holds its plans** and one workspace fitted to all of
  them, so that no pass allocates; a workspace that cannot be fitted
  refuses the opening as a plan that does not derive, its change `too
  deep`.

## Converting

### What the engine sends

- **In order:** the record is encoded at the engine's layout, each part
  it carries first converted down by its Keep plan, so its jig field
  holds the part at the worker's layout; then the record, as its
  `FromEngine` value, by that plan. The result's first byte is the kind's
  tag at the worker's layout, the frame's kind `0x0180` plus it, and the
  rest is the body.
- **A resumed window:** each turn of `Assignment.transcript` is converted
  on its own; one that refuses refuses the assignment.
- **A resumed run's parts:** the engine drops the kept parts the
  worker's layout refuses and sends the rest; where the worker's layout
  has no `parts` field, an assignment with kept parts is refused.
- **Within bounds:** each conversion writes into a buffer bounded by the
  field that holds its result, or for a frame by the worker's largest
  body of that kind; a result past it refuses the value, as one the
  worker's layout cannot keep.
- **A kind the worker's layout lacks** is one the engine does not send.
  The kinds sent only where a channel has them (`restarting`, `pause`,
  `figures`, `part kept`, `part busy`, `output kept`, `output busy`,
  `read usage`, `model given`) are sent where the worker's layout has a
  `FromEngine` variant of that name: the engine asks its channel's
  plans, not a version.

### What the engine receives

- **In order:** the frame's kind, less `0x0100`, is the tag at the
  worker's layout; the tag and the body, as a `FromWorker` value, are
  converted up by that plan, giving the engine's tag and body; the body
  is decoded by the engine's own codec, then each part it carries is
  converted up by its Read plan before the component hands anything to
  its owner.
- **Within bounds:** the engine's own largest body of the kind, and the
  field's bound for a part.
- **A kind the engine's layout lacks** is not among the engine's terms,
  so the worker does not send it (`wires.md`, Terms).

### The worker

- **Its own layouts alone:** the worker's link encodes and decodes at
  its build's layouts, states its texts at the opening, and translates
  nothing; its hand-out reads charters, windows and items at its own
  versions. Of the engine's layouts it reads nothing but its terms.

## Refusals

A plan's refusal names its part by the plan's source text, as skein's
`Plan::refusal` gives it: the engine's for what it sends and the
worker's for what it receives. WHY is `variant`, `field`, `narrowed` or
`absent`, skein's `Refused`; `too large` for a result past its bound;
`malformed`; `written converter required`; or a written converter's own
words.

### An assignment or a job

- **Refused for that worker** when a conversion of the record or of a
  part it carries refuses: the engine's component sends nothing and
  answers its domain itself, refused *untranslated*, its text `the
  worker's layout cannot keep WIRE DECLARATION.PART: WHY`, which the
  task's retry notice gives.
- **Its cost:** no failure; the task claims again after a pause, with no
  try spent, and the engine keeps that task off that channel until the
  channel is lost, while the channel takes every other run and job. With
  no other worker, the task waits, its notice saying why. Whether an
  assignment goes down depends on its values, not on its layouts alone
  (an option appended at none goes down), so trying it is the judge, once
  per task and channel.

### To a running attempt

- **Everything sent to a run already on a worker:** `message`,
  `relayed`, `turn_kept`, `turn_busy`, `part_kept`, `part_busy`,
  `output_kept`, `output_busy`, `acknowledge`, `cancel`, `grant` and
  `asked`, with the host's own `sources`, `check`, `sign_out` and
  `read_list`, which cannot wait. One whose conversion refuses is
  discarded, its owner told the kind and the words above, and the
  channel is marked mismatched, so the engine places nothing more there
  while what it hosts goes on (`wires.md`).
- **A redeploy's order costs refusals, never correctness:** no gate holds
  these kinds total across layouts; a change a running attempt's records
  cannot carry to the previous build's workers is met by draining them.

### What the engine receives

- **A value its Read plan refuses,** or one past the engine's bound once
  converted, is a body of its kind that does not decode, handled as the
  component handles one; its owner is told the kind and `WIRE
  DECLARATION.PART: WHY`. A part's likewise, as a part that does not
  decode.

### What a worker's layouts cannot keep, listed

- **A gap** is a part of what the engine sends whose Keep plan may refuse
  a value: each refusal of each Keep plan above, for `FromEngine` and for
  each part the engine sends, in the table's order. A `FromEngine`
  variant sent only where the worker's layout has it is no gap; a wire at
  the engine's layout has none; a written pass lists none, since which
  values it refuses is its owner's.
- **Listed for a kept opening** (`jig_protocol_engine_workers::gaps`),
  with the engine stopped, deriving the plans as the opening does, each
  gap in the words above.

## Written converters

- **The rule:** a change of a wire's value type that no plan derives (a
  retype, a reshape) is converted by its owner's written converter: one
  function for the value type, from one layout to another given both
  texts, the same one its store's written job calls for a stored value
  of that type. It runs where the value type's plan would, either way,
  and one way may refuse. The common changes need none: a field added
  with a default, a field dropped with its tombstone (`dropped name: type
  = default`), a variant added, a bound widened.
- **Declared by its wire's owner,** as data the opening reads: a written
  entry names the wire, the value type's declaration and the worker's
  layout of it, and says that its owner's converter takes that value type
  between that layout and the engine's own, both ways. jig declares its
  four wires' entries (`jig_protocol_worker_wire::written`), the
  application its own. None is declared today.
- **Where it runs, the value waits for its owner.** Step code calls no
  function an owner hands in, so the engine's component holds the value
  where its pass would run and says a conversion waits; its service lends
  the value, calls the wire owner's converter (jig's,
  `jig_protocol_worker_wire::convert`, for its four wires; the
  application's for its own), and answers with the bytes or the refusal
  before it routes anything else of the component's. One value waits at
  a time, the oldest first; while a channel's value waits, that channel
  reads nothing more, and its later sends wait behind it, in order, at
  most the channel's output frames, one past them unsent as a full
  output's is. A refusal is a plan's refusal, named by the value type,
  the converter's declaration and part, and its why; a channel gone while
  its value waits takes the answer as nothing.

## The application's wires

- **An application states its wires after jig's four,** each a `Spoken`
  of its crate's current text, its frozen version and its layout, and
  gives a root for each part it carries (`Carried`: items, left, saved,
  preparation, guides, job spec, job result, grant, ask, answer), naming
  its wire and declaration; a part's direction is its root's, and a part
  with no root crosses unconverted.
- **Both components check the roots and written entries when made:** one
  naming a wire with no `Spoken`, a declaration its text lacks, or, for
  a written entry, a value type named twice at one layout, refuses the
  component's construction. An engine given schemas prepared from its own
  texts refuses what one given none refuses, with the same words, and
  parses every worker's text at its opening, never taking it from the
  prepared ones.
