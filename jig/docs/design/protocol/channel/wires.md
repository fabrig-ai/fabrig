Contract: the worker channel's opening (its magic, version, credential, reasons, wires, kinds' table and terms) and who it admits; every engine and worker build, of this and other versions, opens by it, and kept openings are judged by it.

# The channel's opening and its wires

What an engine and a worker of two builds tell each other at their
channel's opening, and what the engine checks before its domain hears
anything. The fields are the schema's,
[`worker-wire-v22.schema`](../../../../crates/jig-protocol-worker-wire/schema/worker-wire-v22.schema)
(`Wire`, `Credential`, `Opening`, `Mismatch`, `Refusal`, `FromWorker`,
`FromEngine`); how the engine then converts between layouts is
[`layouts.md`](layouts.md), and what each record means is
[`records.md`](records.md).

## In one page

- **skein's opening:** `Open` from the worker, `Accept` or `Refuse` from
  the engine, then each side's `Terms` (skein's framed channel). The
  worker always dials; the engine never connects to a worker.
- **The magic** is `jigw`, `jig_protocol_worker_wire::MAGIC`; the
  channel's one version is `jig-worker-wire`'s, 22, agreed by skein's
  opening with each side's range that one version.
- **Versions are frozen:** each wire's version is its schema's header and
  no longer moves; a layout is its text's family fingerprint, and the
  layout, not the version, says what a side speaks.
- **The worker states its wires** in its credential: for each, its name,
  its layout and its current text. The engine checks each wire it
  speaks and accepts with the worker's kinds' table, so frames cross at
  the worker's layout and the engine converts them.
- **A version refusal at an assignment** stays a refusal: the task claims
  again after a pause, spending no try.

## The credential

- **Its fields:** the worker's name, which a worker setting names; its
  secret; the wires it speaks, each by name, layout and text; its
  output room in bytes, its `io.output`, taken from its component's
  stream room; and what the opening is for, `link` or `figures` (the
  worker's figures alone, below).
- **The opening's bootstrap:** every build lays out `Credential`, `Wire`
  and `Opening` alike, since the engine reads a worker's credential
  before it knows its layouts. A change to any of them is one no plan
  carries, which restarts every part together at its redeploy; a
  focused test (`the_credential_bootstrap_layouts_are_fixed`) holds
  their layout to a fingerprint written in the test.
- **Every text, every opening.** The worker cannot know before the
  engine answers which of its layouts differ, and the engine needs the
  worker's kinds' table before it accepts, so the credential carries
  each wire's text whatever the engine's layouts: a few tens of KB once
  per connection.
- **What a side speaks** is a `Spoken` per wire: jig's four,
  `jig-worker-wire`, `smith-pieces`, `smith-charter` and
  `smith-transcript`, in that order, then the application's, each name
  once (`jig_protocol_worker_wire::spoken`). The engine checks the same
  list from its own side.
- **Frozen versions:** `jig-worker-wire` 22, `smith-pieces` 1,
  `smith-charter` 5, `smith-transcript` 8, the application's at theirs.
  A versioned record's head keeps that number, so no byte of one layout
  moves. A focused test in each wire's crate holds its header at its
  frozen number.

## The engine's check, in order

Before its domain hears anything, the first that fails refusing the
channel:

1. **The name and the secret.** The secret is hashed with SHA-256 and
   compared in constant time with the digest the name's worker setting
   holds, from the table the core gives the component. An unknown name,
   a withdrawn one and a wrong secret are one refusal, *not admitted*,
   so names cannot be probed; a worker setting with no digest is
   admitted on an in-process listener alone. A credential that does not
   decode is *unauthorized*.
2. **The wires,** below, or *wires*.
3. **For a figures opening:** the engine has figures from its owner, or
   *starting*; nothing further is checked, and it is never *busy* and
   replaces nothing.
4. **For a link opening, the worker's `io.output`,** equal to the
   engine's stream room, or skein's *limits*, its text `engine io.output
   E bytes differs from worker io.output W bytes; change io.output to
   agree`. This precedes replacing an existing channel.
5. **Room for one more channel:** `fleet.workers` less the authenticated
   link channels open, or *busy*. An opening under the name of a worker
   that has a link channel always has room: it replaces that channel.

Then **terms**, at the channel's ready event: each side states the
largest body it takes of each kind, and checks the other's against the
largest it may send, refusing with skein's *limits*, naming the kind,
where one does not fit. An engine and a worker given different limits
are told at the opening, not on the first large assignment.

### The wires

For each wire the engine speaks, in its own order:

- the worker states none of that name: `wire NAME: the worker states
  none`;
- its layout is the engine's: nothing more is checked, nothing converts,
  and its text is not parsed;
- `smith-pieces` at another layout: `wire smith-pieces: the worker's
  layout HEX is not the engine's HEX, and pieces cross as written`;
- its text does not parse: `wire NAME: the worker's text does not parse
  at line N`;
- its text's header names another family: `wire NAME: the worker's text
  is of OTHER`;
- its text is not its stated layout: `wire NAME: the worker's text is
  not its layout HEX`;
- a value type of [`layouts.md`](layouts.md) with no plan, and no
  written entry, in a direction it crosses: `wire NAME VALUE: no plan
  DIRECTION: CHANGE at DECLARATION.PART`, DIRECTION `from the worker`
  for Read and `to the worker` for Keep, CHANGE skein's `Why` in words
  (`no such root`, `no default`, `retyped`, `reshaped`, `variant
  dropped`, `payload changed`, `held on one side`, `pieces`, `too
  deep`), the part named as skein names it in the text, and `.PART`
  left out where the change names a declaration alone;
- a bound of the worker's `jig-worker-wire` text that the engine's
  limits do not give: `wire jig-worker-wire: the worker's text bounds
  DECLARATION by LIMIT, which the engine lacks`.

HEX is a layout's first 8 bytes in lowercase hex. A worker that states
one name twice is refused first, `wire NAME: stated twice`. A wire the
worker states and the engine does not speak is passed over. Each text
is cut to the refusal's 256 bytes.

### Reasons

jig's reasons start at 256, where skein's channel reserves them; their
numbers are `jig_protocol_worker_wire::Reason`'s and never change:

| Reason | Number | When |
|---|---|---|
| *unauthorized* | 256 | the credential does not decode |
| *wires* | 257 | a wire, above |
| *busy* | 258 | no room for another channel |
| *replaced* | 259 | a newer opening under the same worker's name |
| *not admitted* | 260 | no worker setting takes the credential, or the fleet refused the hello |
| *stopping* | 261 | the engine is shutting down |
| *starting* | 262 | a figures opening before the engine has figures |

The worker's link refuses its peer with skein's own numbers,
`REFUSED_LIMITS` 2 for terms that do not fit and `REFUSED_FRAMING` 3
for a malformed record. Each refusal an engine sends at an opening
reaches its owner with its reason and text, and the worker's link hands
its owner each refusal it hears before it redials after its backoff.

### One channel per worker

- **A second link opening under a worker's name** is the worker back
  before the engine noticed it gone: the engine refuses the older channel
  with *replaced*, best effort, and its domain hears that channel lost,
  before it accepts the newer one.
- **The fleet knows workers by their channels,** each named by a token
  the engine gives and never reuses; the worker's name stays in the
  protocol layer, for authentication and operators.

### The hello

- **The worker's first record,** after both terms; the engine's domain
  hears a channel only with its hello, and takes nothing before it. A
  channel refused or lost before its hello is never announced.
- **The fleet may refuse it,** and the channel is then refused *not
  admitted*, the fleet's reason as its text; the worker redials after
  its backoff, as after any refusal.
- **Deadlines:** the opening within the handshake's deadline from the
  connection; the hello within the hello's deadline from `Accept`.
- **The statement handed up whole:** once the hello decodes, the
  engine's side hands its owner the worker's name, the wires that
  convert, in the engine's order, and what the worker stated: its wires
  as its credential gives them, its `io.output`, its terms, and the job
  kinds its hello declares, so its owner may keep the opening. A channel
  lost or refused before its hello hands up none.
- **A kept opening is judged by the same checks**
  (`jig_protocol_engine_workers::judge`): the wires, then the
  `io.output` against the engine's room, then the terms against the
  largest body of each kind the engine sends at the worker's table,
  word for word the opening's texts, so a kept opening judged by a new
  build says what that build's opening would refuse it with. It reads
  no job kinds: those are the fleet's to judge at the hello.

## The kinds' table

- **Two enumerations,** the schema's last declarations: `FromWorker`, the
  kinds the worker sends, and `FromEngine`, the kinds the engine sends,
  each variant holding its kind's record.
- **A kind's number is its variant's place** at the worker's layout:
  `0x0100` plus its tag in `FromWorker`, `0x0180` plus its tag in
  `FromEngine`. Every frame on a channel is at the worker's layout, so
  its numbers are the worker's, and the engine maps them by name.
- **The worker's table** is built by the engine from the worker's
  `jig-worker-wire` text: each variant of `FromEngine` a kind it sends,
  each variant of `FromWorker` that the engine's `FromWorker` has by name
  a kind it receives, with the largest body of its record at the
  worker's layout, from the text's bounds within the engine's limits.
  The engine accepts the channel with it; a worker at the engine's
  layout is accepted with the engine's own table.
- **`KINDS` follows the schema:** a focused test holds every rule of
  `KINDS` equal to its variant's number, direction and record, and every
  variant to a rule.
- **No frame is an enumeration's value on the wire:** a body is its
  kind's record alone; the conversion puts the tag before it.

## Terms

- **Each side states and checks terms from its channel's table:** the
  worker from its own, the engine from the worker's, each the largest
  body of each kind it receives.
- **So the engine's terms list only what it reads:** a kind of the
  worker's that the engine's layout lacks is not in its table. The
  worker sends such a kind only where it may go unsent (`paused`,
  `part`, `guides`, `model`, `output`, the usage notices): absent from
  the engine's terms, it is not sent. Any other kind absent refuses the
  opening at the worker with skein's *limits*, naming it.
- **A limit both sides must share** is stated beside the wires: the
  worker's `io.output` in the credential.

## A version mismatch at an assignment

- **The refusal** is `Refusal::version`, a `Mismatch`: the wire, the
  version the refused bytes carry, and the range the worker reads. The
  worker writes its own one version as both `lowest` and `highest`, and
  the engine reads `highest` alone: the record keeps its layout, so a
  worker of any build is read alike.
- **Made by the worker:** its hand-out answers a charter whose first two
  bytes are another `smith-charter` version, or a resumed turn of
  another `smith-transcript` version, with this refusal in place of
  invalid; the application answers its own items so. The engine
  converts every one to the worker's layout first, so a refusal is a bug
  of the engine's conversion. Bytes of the worker's version that do not
  decode stay invalid.
- **Its cost on the engine:** no failure. The run ends refused, as a
  refusal before anything ran: the task claims again after a pause, with
  no bound and no try spent, its retry notice's reason `version
  mismatch: WIRE N, the worker reads V`.
- **The fleet places nothing more on that channel:** a channel that
  answered a version refusal, or whose engine could not send a running
  attempt what it holds, is marked mismatched; until it is lost the
  fleet places no run and no job on it, as on a draining one, while what
  it hosts goes on. The worker's next channel is checked again.
