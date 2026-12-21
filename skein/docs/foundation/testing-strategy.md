# Testing strategy

Provisional, 2026-10-03, revised 2026-10-30. How code in skein and in
every service built on it is tested. Read it with programming-model.md,
whose terms it uses, before writing or reviewing tests.

**How to read this.** Section 1 is the whole strategy in one page. The
sections after it take each part in turn: the tiers, faults, the fakes
that stand in for neighbours, keeping the simulator honest, what every
world checks, scenarios and the referee, the two suites, where a
failure is fixed, and a test's shape.

## 1. In one page

- **Each tier makes one more layer real.** The bottom tier tests one step
  function; each tier above runs more of the code for real and fakes the
  rest, up to everything on the real kernel. A tier is added when the
  layer it makes real is built.
- **Behaviour above, mechanics below.** Domain worlds run the domain with
  no protocol and no io, and test what the service does; most of a
  service's tests live there. The tiers from machine worlds up test how
  bytes, buffers, cancellations and the loop behave under faults.
- **One thread, one loop, in every world.** A world follows the mechanics
  of programming-model.md: its one loop drives every step machine in it
  (the code under test, its fakes, the referee), so between two
  iterations the whole world is a frozen snapshot that checks can inspect
  and reason about. The tiers differ in what sits under the loop.
- **Deterministic up to the real loop.** Every tier below it owns the
  clock, the seeds and the kernel, so a seed replays to the same run.
  The real loop trades replay for the real kernel. TLS is not
  deterministic, so the replaying tiers run in plaintext.
- **The same work at every run.** Every focused and fuzzy test, the real
  loop's and end to end's included, passes or fails alike at every run of
  the same code and does the same work, so its CPU moves only when the
  code beneath it does, within the gate's tolerance (8.1). A test whose
  work rides on entropy, the real clock or a race is repaired at its
  cause (section 10). Fresh seeds run beside the suites, in campaigns
  after landing, and each of their cases replays alone from its seed (8).
- **End to end, few tests.** Above the real loop, the binaries run as
  they ship, as processes, against fakes in the focused suite or the real
  backends in a live suite run by choice: one test per path through
  `main` or integration point, never a behaviour a lower tier shows.
- **Faults everywhere, limits tiny.** Worlds run with the entrances'
  limits small enough to reach every admission point, and the watermark
  low enough to make new work wait, and inject faults in every state,
  drawn from the seed.
- **Fakes are step machines too.** A fake uses the kit's neutral
  vocabulary where there is one, checks its client as it goes, and is
  the same at every tier; only the face it shows changes.
- **Two kinds of neighbour.** Peers sit across a wire and meet the code as
  bytes. The kernel sits under io; its fake is skein's simulator, which a
  conformance suite holds to the real kernel.
- **Every world checks the same things:** contracts as it goes,
  invariants once it settles, a teardown that waits on nothing but io,
  memory under each scenario's ceiling, replay, and transition coverage. A
  scenario's own expectations go in a referee.
- **Focused tests for quick feedback, both suites at the gate.** Focused
  tests are fast feedback during development; the fuzzy suite is slow,
  left alone or run in part. The merge gate runs both suites in full.
- **A failure is fixed in the lowest tier that shows it.** skein tests the
  kit and a service tests itself: a failure in a service's world that
  comes from skein is reproduced and fixed in skein's own tier.
- **A test reads as what it shows.** One behaviour, the setup its
  assertion reads, written once; its fixtures and sizes named, a limit
  that refuses tested from both sides and one an assertion guards at
  its bound, a table's rows carrying data, and a recorded
  stream edited as records (section 10).

## 2. The tiers

Every tier between step tests and end to end is a world: one thread,
whose one loop drives the code under test, its fakes and the referee,
iteration by iteration, and runs its checks between iterations. What sits
under the loop is what changes from tier to tier: nothing, byte streams
between two ends, the simulator, or the real ring.

| Tier | Real | Faked | Whose | Replays |
|---|---|---|---|---|
| step tests | one step function, or one lib container | its events, by hand | both | yes |
| domain worlds | one domain with its child domains, or one child domain | its parent and neighbours: scripted, or fakes | a service's | yes |
| system worlds | several domains together | the peers and the machine, at their domain faces | a service's | yes |
| machine worlds | one protocol machine | the stream below, the user above, the peer's bytes | both | yes |
| protocol worlds | both ends of a connection: machine stacks, and the protocol layers and domains above them where they exist | the bytes between the two ends | both | yes, in plaintext |
| io worlds | io | the step above it, scripted; the kernel, by the simulator | skein's | yes |
| simulated worlds | every layer: each process's `iterate` | the kernel, the network and the machine, by the simulator | both | yes, in plaintext |
| real loop | the service as it ships, the services it spawns, and its fakes, in one loop over one real ring | the peers, as fakes on loopback sockets; nothing below | both | no |
| end to end | the service's binaries as they ship, as processes with their own loops | the peers, as fakes on loopback, or nothing when live | both | no |

### 2.1 Step tests

A crate's own tests feed a step function events and inspect the requests
it emits, or drive one container through its operations: one transition,
a full queue, a stale handle, a refusal at the entrance, a deadline that
fires as it is cancelled. lib's containers are tested hardest, since
every layer of every service stands on them.

### 2.2 Domain worlds

A domain world runs one domain in a loop, from a seed: a child domain
with the world as its parent, or a root domain with its children beneath
it. Each child domain has a world of its own, and so does the root. The
world plays everything else. It scripts the neighbours that are the
service's own, taking liberties the real ones do not, and uses fakes for
the peers and the machine. Where a peer has a neutral vocabulary, the
world joins the fake at its step (4). Where vocabularies differ, the
world translates as a protocol layer would.

Behaviour is tested here. Domain worlds come first: they can run as soon
as the domain exists, long before its protocol layer and io.

### 2.3 System worlds

A system world is a domain world where several domains meet, each real:
the components of one service, or several services' domains. It aims at
what crosses them, which no single domain's world can see. It is still
the domain layer only: where a protocol layer will sit, the world
translates.

### 2.4 Machine worlds

A machine world runs one protocol machine from a seed, and plays both of
its neighbours:

- **The side below:** a stream that delivers what was demanded (exactly,
  or what has arrived of it), from peer bytes cut at random; that grants
  room late; that ends early, or fails.
- **The side above:** a user that demands slowly, stops demanding,
  requests at awkward moments, and closes in every state.

The peer's bytes are transcripts written by real implementations (4.1),
messages generated valid from the seed, and those messages mutated. Most
of a machine's tests live here, and so does its fuzz target.

### 2.5 Protocol worlds

A protocol world builds both ends of a connection, as two services would:
their machine stacks and, where they exist, the protocol layers and
domains above them. It joins the two bottoms with an in-memory stream in
each direction, cut and joined at random. It tests what stacking and
translation add:

- framing and codecs, such as the JSON a peer writes inside a message;
- flow control through every machine, so a slow reader at the top of one
  end stops the writer at the top of the other;
- a response that arrives mid-upload, and one end closing while the
  other is still sending.

What the top of one end sent is what the top of the other received.

### 2.6 io worlds

An io world runs io over the simulator, with a scripted owner as the step
above it: listens, connects, streams, files and spawns, in an order the
test chooses, with closes and aborts in every state. It tests what io
adds: buffers in flight, cancellation, settling, graceful close, the
receive and send queues, and the accept budget. These worlds are skein's.
A service does not retest io.

### 2.7 Simulated worlds

A simulated world runs each process's `iterate`, the function its shell
runs, and the simulator plays the kernel under them: the ring, the
network between the processes' sockets, the clock, the seeds, and files
and programs through a fake machine (4.3). Processes come and go: a spawn
may start another service in the same world.

It is the first tier where the loop runs, so it tests what the loop adds:
the two passes, room checked at the kernel's queues and new work held at
the root's watermark, deadlines across layers, and requests made in the
down pass reaped in a later iteration.
skein's simulated worlds run small example services; a service's run the
service itself, with skein's as their template.

### 2.8 The real loop

A real-loop test is still one thread and one loop, but its loop makes real
io_uring calls, through one ring of the shell's kernel, which the whole
world shares as it shares the simulator below. It drives everything
through them: the service as it ships, any service it would spawn, and
its fakes, which follow the same programming model and meet it on
loopback sockets.

- **No service runs a loop of its own.** When one spawns another, the
  harness answers the spawn: it joins the two with real pipes and hosts
  the child in the same loop. A test that starts a service's binary as a
  process is end to end (2.9).
- **Only programs that are not step machines** (git, a shell) run outside
  the loop, as real child processes in a scratch directory.
- **Between iterations the test sees a frozen snapshot,** as in every
  other world, so its checks and its referee work as they do lower down,
  with deadlines on the real clock. The kernel does not stop meanwhile:
  bytes still arrive and children still run, and the loop sees them as it
  reaps.
- **A run starved of CPU is not a failure** (the user, 10-26). The
  loop's patience bounds the run's own work, which needs the CPU; on a
  loaded machine the kernel may not give it. When a run reaches its
  patience, the harness reads its loop thread's scheduler accounting
  since the run began: the CPU time it used, and the time it waited
  runnable for a CPU. The run is **starved** when it waited runnable for
  at least half its patience: with that much of it denied, the bound
  can't judge the run (a loop deliberately starved on one CPU still got
  a tenth of it, so CPU alone tells nothing, 10-27). A starved
  run ends as a pass that says so, one line naming both figures, and the
  verdicts count such passes. Every other run that reaches its patience
  fails as before, a loop that sat idle waiting for what never came among
  them: idle is not starved, and its few milliseconds of CPU are the
  bug's signature, not the machine's.

It shows what only the real kernel can: the ring adapter's `unsafe`,
under a sanitizer; the probe at startup; signals; TLS; a process tree
that ends; real programs' output. It does not replay. A failure found
there is rerun lower down as a scenario, where it does.

### 2.9 End to end

An end-to-end test runs the service's binaries as they ship: processes,
each started by its own `main` and running its own loop, joined by real
pipes and sockets, and by a pseudo-terminal where a person would sit. The
test's side is still one thread and one loop over the real ring. It
drives the fakes on loopback and the scripted person, and starts the
service as a child.

It sees the service only from outside:
- what its peers and the person received;
- its exit and its standard error;
- the files it left;
- the trace it was configured to write.

There is no snapshot of the service between iterations, and no memory
check inside it. It does not replay.

It shows what only processes show:
- `main`'s wiring, from its arguments and settings to its startup checks;
- a service starting another by its program;
- the signal mask, and a terminal's signals;
- exit codes.

A failure found there is rerun lower down.

- **Against fakes,** it is hermetic and runs in the focused suite, within
  its budget. These tests are few: one per path through `main`, not one
  per behaviour.
- **Live,** the real backends replace the fakes: providers, issuers,
  remotes. Live tests need credentials, spend a subscription's usage and
  depend on the network, so they form a suite of their own, run by
  choice, never at the gate (section 8).

### 2.10 Deadlines on the real clock

2.8's rule holds for every deadline a harness keeps on the real clock,
not only the real loop's patience: a referee's judge, a child's exit, a
socket's answer, a browser's step, a recorder's reply, in every tree.
Within the tier's wall hard limit this measured-starvation rule stands;
expiry of that hard limit is always starved under 8.1, whatever the
scheduler accounting says.

- **One rule:** when such a deadline passes, the harness reads the
  scheduler accounting of what it was waiting on since the wait began:
  its own thread, and an owned process tree's where it has one (its
  cgroup's CPU pressure, or each owned thread's runnable wait). Waited
  runnable for at least half the deadline is **starved**: the harness
  ends what it owns, the test ends as a pass that says so in one line
  naming the figures, and the counts below see it. Anything else fails
  as before: idle is not starved, and accounting the kernel does not
  keep (absent, zeros, unreadable) never makes a run starved.
- **Only an unanswered wait can be starved.** An assertion that fails, a
  refusal, a protocol error or a bad exit fails whatever the load; a
  harness never turns a failure into a pass because the machine was
  busy.
- **One mechanism, in skein's test kit,** which every tree's harnesses
  use; no harness arms a deadline on the real clock beside it. A product
  timeout a test proves (a setting whose expiry is the behaviour under
  test) is not a harness deadline and keeps its own check.
- **Starved passes are counted:** each says so on one line, and the
  merge gate reports how many tests were starved apart from passes and
  failures. A batch whose only blemishes are starved tests is green, and
  a test that starves often is looked at as a slow one is (section 8).

## 3. Faults

Every world below the real loop draws its faults from its seed:

- **Tiny limits.** Every entrance's limit is small enough that a run
  reaches every admission point (a slab of capacity 2), and a root's
  watermark low enough that new work waits behind admitted work. The
  queues between a service's own components have no capacity to exhaust.
- **Cancellation and timeout in every state,** and completions that
  arrive after their cancel.
- **Refusal at every admission point.**
- **Short reads and writes,** bytes cut and joined at random, latency.
- **Resets, refused connections, failures** of what a neighbour does.

A fault that is configured but never falls tests nothing. A sweep over
seeds asserts that each fault it injects fell at least once, and that
each outcome a race allows (a cancel that wins, one that loses) appeared.

## 4. Neighbours and their fakes

What every fake shares:

- **A step machine,** following programming-model.md, when more than one
  tier needs it, so that the simulator and the real loop can host it as
  they host the service. What only one world needs stays in that world,
  as a script specialised to what the world aims at.
- **The neighbour's neutral vocabulary.** Where the kit has a neutral
  vocabulary for a neighbour, as `skein-forge` has for forges, its fake
  speaks it, and a domain world joins the fake at its step with nothing
  translating between them. What one backend does that another does not
  is a mode of the fake, named for its dialect. A fake of a neighbour with
  no neutral vocabulary keeps one of its own, and a world, or a protocol
  layer, translates. A separate vocabulary finds no misreading by itself:
  a backend's quirk is found against the real backend or in the field,
  and taught to the fake either way. So the referee is real bytes, not
  separate types: transcripts (4.1) and conformance against the real
  backend, where each quirk lands as a case before its mode's behaviour.
- **It checks its client.** It refuses what the real neighbour refuses,
  and asserts what the real neighbour's contract guarantees.
- **Faults are configured,** and drawn from the seed (section 3).
- **One fake, every tier.** A fake's state machines are the same at every
  tier, and only the face it shows changes. A scenario written for the
  fakes then runs unchanged wherever they appear (section 7).
- **Some fakes are temporary.** A fake of the service's own component
  stands in until the real one exists, then retires.

Tests are ordinary Rust: test code may `unwrap`, `expect`, `panic!` and
index, which the lints allow in tests. A fake that runs as a step machine
may not.

### 4.1 Peers

A peer meets the code as bytes on a stream. Its fake grows the layers
the code facing it grows, and each tier joins the two at the lowest layer
both have: in domain worlds, the domain meets the fake's neutral face,
or the world translates where the peer has no neutral vocabulary (4); in
protocol worlds, bytes pass between the two stacks; in
simulated worlds, the simulated network joins them; in the real loop,
sockets do.

A machine's peer is not only the other side of the same machine. Two
sides written together can share one misreading of the protocol and
agree on it, so each machine is also fed **transcripts**: requests and
responses captured from real clients and servers, kept as files beside
the machine's tests, each with what it must decode to. A peer that
misbehaves the way real peers do (an oversized head, a chunk size that
overflows, an event that never ends, a document nested too deep) is a
transcript too.

### 4.2 The kernel

The kernel is not a peer. It answers io's records, and its fake is one:
skein's simulator, behind the same submit and reap as the shell's
kernel. It decides when and how each operation completes, races every
cancel, plays the network between the world's sockets, and owns the
clock, jumping it to the next completion or deadline when every process
is idle. Every choice is drawn from the seed.

It checks its client. It fails the world on each broken invariant of the
kernel boundary (an operation on a closed descriptor, a token already in
flight), and asserts its promises: one completion per operation, every
record handed back, nothing in flight at quiescence.

### 4.3 The machine

The machine is the files and programs under io. There is no wire to meet
it at, so its fake grows no protocol or io layers: it stays one set of
state machines, with a face for whichever layer sits just above it:

| Real down to | The machine's face | It answers |
|---|---|---|
| the domain | domain face | typed operations: files, commands, searches |
| the protocol layer | io face | io's records: open, read, write, spawn, bytes on a pipe, an exit |
| io | behind the simulator | the file and process operations the simulator passes on |
| everything | none | the real kernel, in a sandbox |

skein's own tests use a minimal fake machine: a few files beneath a root,
a program that echoes its input, one that exits with a given status, and
one that never exits. It also supplies shared generic file/git mechanics
in `skein-fake-checkout` (../design/testing/fakes/README.md). These kits know no service's
policy or delivery lifecycle. A service's fake machine, its adapters and
scenarios remain the service's.

### 4.4 TLS

TLS is not deterministic: its cryptography draws entropy from the kernel.
It is tested on its own, with in-memory handshakes against itself under
every split of the ciphertext, against transcripts where they can be
replayed, and in the real loop. The replaying tiers run in plaintext, so
a component that connects with TLS also connects in plaintext to an
address on loopback, for them and for servers on the same machine.

## 5. Keeping the simulator honest

Every tier between io worlds and the real loop trusts the simulator. A
simulator that drifts from the kernel tests the wrong thing, so:

- **One conformance suite runs against every backend:** the ring on the
  real kernel (loopback sockets, a scratch directory), the simulator, and
  any backend added later. Each run checks that the backend answers as
  the kernel boundary allows, and its checks name the rule behind each
  assertion.
- **Where the simulator draws among outcomes the kernel allows** (a short
  send, a cancel that loses its race), the suite checks that the kernel's
  answer is one of them, and that the simulator shows every one of them
  over its seeds. **Where the kernel answers one way,** the simulator
  must too.
- **A behaviour found in the kernel that the simulator lacks** goes into
  the suite first, then into the simulator.

## 6. What every world checks

The harness checks, in every world and in the simulator:

- **Contracts as it goes:** one terminal event per request, one reply per
  `ReplyTo`, no buffer or edge queue past its cap, admitted work always
  taken (programming-model.md, 7.1), and each component's own contracts.
- **Invariants once it settles:** no live entities (every slab empty),
  nothing in flight, every record handed back, every child gone and its
  pipes read to the end, every answer taken once; and ownership is a
  tree, with no orphans. A child its owner ended, which ended by a
  signal, may leave output unread: closing a child kills its group, and
  an abort closes a pipe at once, leaving what it had not read (../design/runtime/io/README.md
  ). A child that exited with its own status has its output read
  to the end, but for an output pipe the world abandons by name before
  its end, standing for an owner that is gone: that pipe alone may leave
  output unread, and every other check still holds.
- **The teardown invariant:** a world that ends by itself ends with no
  deadline firing after the last word other than io's own: its close and
  retry deadlines, and the stall deadlines owners state for files (../design/runtime/io/README.md
  ; programming-model.md, 5.2).
  - **The last word** is the point the scenario names: by default, its
    referee's last expectation met. A scenario about a keep or idle time
    names its last word after the time it is about.
  - **A world that ends by itself** is one whose processes settle with
    nothing injected after the last word. One that ends on a shutdown the
    referee injects has its last word after the shutdown has arrived.
  - **How it is checked.** Each process tells the harness its earliest
    deadline outside io's own (../design/runtime/README.md). After
    the last word, the harness fails the world, naming the process and
    its deadline, when time has to reach that deadline before the world
    settles: when the replaying tiers move the clock to it, or when the
    real loop wakes for it.
  - A fault that stalls an operation meets io's close deadline while it
    closes, or its stall deadline while it is open, which the invariant
    allows: both fire only on a stall, and bound it.

  The harness checks it once, for every world of every service: no
  service writes its own.
- **Times as they ship.** A time that ends something by passing (a keep,
  an idle time, a linger) runs at its shipped value, or beyond the
  world's horizon, the referee's last deadline, unless the scenario is
  about it. It is never shortened so that a world settles sooner: a short
  one hides the very wait the teardown invariant looks for. Simulated
  time is free, so a shipped value costs nothing below the real loop, and
  nothing in it once owners close what they keep. The tiny limits of
  section 3 are capacities, not these times.
- **Fakes do not end their clients.** A fake peer never hangs up, resets
  or goes quiet to help its client settle, unless the scenario is about
  that hang-up: a client must end what it owns by itself, as it must
  against a real peer that keeps its connections open.
- **Memory:** a counting allocator measures the most each part held, and
  the simulator checks at every iteration that it stays under the
  scenario's ceiling (programming-model.md, 6.3). A ceiling is an upper
  bound with headroom, a named constant beside the one test that checks
  it, set a quarter above the peak measured when it is made, rounded up
  to two significant digits (a 79,584-byte peak takes 100,000), with no
  write mode: it moves by hand when a real change passes it,
  never on a type's size, and a figure split into terms is one ceiling on
  its total. Exact checks are for contracts only: nothing held after a
  release, the ledger's account of what a process freed, a byte price
  equal to what the allocator saw, an edge's formula equal to the size it
  bounds. A scenario that must reach its limits shows it by what it holds
  (entities, entries, bytes queued), never by nearly filling a formula.
  Whatever a world's harness does to a process's own containers
  (delivering its completions, draining its submissions) runs inside that
  process's account, so a container that grows on the harness's push is
  charged to its process.
- **Replay:** a seed replays to the same trace, and to the same digest of
  the state, which state types derive `Hash` for.
- **Transition coverage:** each cell of a state machine is a handler
  function (programming-model.md, 5.4), so function coverage of the
  handlers over a run (`cargo llvm-cov`) lists the transitions exercised
  and those never reached.

On top of these, the fakes check their clients (section 4) and the
referee checks the scenario's expectations (section 7). Each machine, and
each of a service's decoders, is fuzzed alone with `cargo fuzz`, fed
`Bytes` under every demand; step functions are fuzzed with recorded event
sequences.

- **A fuzz target lives in the world of what it fuzzes,** since no package
  depends on a world (../design/testing/layout.md, 1): its body is a
  public function of the world library's `fuzz` module, naming no
  libFuzzer type, which panics on a failed check as the world does; its
  libFuzzer binary is one line in the package's `fuzz/targets/`, its seeds
  and dictionary beside it. A failure names the check on its message's
  first line and what replays it on the lines after, so that one fault
  makes one signature (`tools/tiers/cli.md`). The HTTP machines' are
  ../design/net/http/README.md; the OAuth issuer's,
  ../design/oauth/issuer.md.
- **Off the gate:** the gate's clippy compiles every target, so none rots,
  and none runs in the gate or the delivery check, whose tests do the same
  work at every run (section 1). `tools/fuzz/run` runs them by hand
  (`tools/fuzz/README.md`).
- **A finding is pinned** in the lowest tier that shows it (section 9): an
  HTTP finding as a hostile transcript with its expectation or as a step
  test, an issuer's as a step test. The nearest sweep is widened where its
  draws couldn't reach the finding's kind. The input's bytes go into the
  transcript or the test, and join the target's seeds where they aren't
  the transcripts, never as a committed crash file.

## 7. Scenarios and the referee

A **scenario** is what a test sets up, in the fakes' own terms, with a
seed: what each peer will say, the data it holds, and the faults to
inject. Since a fake is the same at every tier, a scenario runs at every
tier its fakes reach, and a failure found high up reruns lower down,
where it replays.

A scenario's expectations are a step machine of their own, the
**referee**, which runs in the loop beside everything else, at every
tier:

- **It has the shape of every step:** its own state, events in, requests
  out, and a deadline table of its own. In the replaying tiers its
  deadlines are simulated time, so "within an hour" takes milliseconds.
- **It watches from outside:** what the fakes saw and the facts the
  service emits, never a service's state. What it sees is then the same at
  every tier, and its expectations are written once.
- **Two kinds of expectation.** Safety, what must always or never happen,
  is checked on every observation and fails at once. Liveness, what must
  happen by a deadline, is a deadline armed; one that fires fails the
  test, listing what is still pending.
- **It ends the test:** passed, once every expectation is met and nothing
  is in flight; or failed, with when, why, what was pending, and the
  seed: a finding it returns, which the loop that drives it fails the
  test with (programming-model.md, 10.4).
- **It injects what belongs to no fake:** the network dropping, a
  component restarting, a shutdown.

Boundary contracts and the invariants once things settle are not the
referee's: each tier sees them differently, so each tier's harness keeps
them (section 6). What a scenario expects of the system as a whole goes
in the referee, and travels with the scenario.

A world harness (schedule, trace, ledger of requests, heap, referee)
belongs to the service that built it until a second service needs the
same. Then it moves into skein.

## 8. Two suites

- **Focused tests** check what the code is expected to do: the step tests,
  each world's scenarios, referee tests, replay, and memory under the
  scenarios' ceilings, and the end-to-end tests against fakes. A scenario that needs
  randomness runs the few seeds that show its behaviour, and a cheap random
  world may stand as a smoke test. They run by default (`tools/tiers/one-process
  default`, a binary's tests in one process, with nextest selecting and
  building them: `tools/tiers/README.md`), the layers that replay
  unless the caller asks for others (`tools/tiers/cli.md`), and the suite takes at most **30 seconds** (15 seconds
  before the user's doubling of 10-22, provisional), so it can serve as
  quick feedback during development, as often as is useful.
- **Fuzzy tests** look for what no scenario names: sweeps of many random
  worlds, each settled under every invariant; domains driven at random
  under their ceilings; conformance over many seeds of faults; a
  function against a naive one. They run with the `fuzzy` profile
  (`tools/tiers/one-process fuzzy`), and the
  suite takes at most **2 minutes** (1 minute before the user's doubling of
  10-22, provisional): too slow to run in full at every turn of development.
  It is usually left alone until the merge gate, or run in part (one world's
  sweep, a few seeds) when that is worth it.

**The merge gate runs both suites' layers that replay,** whatever ran
before it: step tests and the domain, system, machine, protocol, io and
simulated worlds, with the repository's checks, which the delivery check
runs too (`tools/tiers/cli.md`). Each owns its clock, its seeds
and its kernel (section 1), so their verdict is the head's alone, and a
main that admits only green heads is green by construction.
**The real loop and end to end run after landing,** at each landing,
each tree's in its slow pair `real-<tree>` (`tools/tiers/README.md`): they trade replay for the real kernel, so their failures and their
cost can follow its scheduling, which is no head's to answer for at the
gate. A red there is the after-landing tier's, repaired from the lowest
tier that shows it (section 9). Anyone's own run of the suites asks for
them with `--layers` (`tools/tiers/cli.md`).
**Live tests** (2.9) are a separate suite, run only with the root
configuration's `live-<tree>` profile, one at a time, with a CPU budget
and a wall hard limit like every tier (8.1). The gate never runs them.

**Campaigns run the fuzzy suite's sweeps after landing, with fresh
seeds** (`temper/docs/design/draft/fuzzy-campaigns.md`, 4 and 5). The
gate keeps its fixed seeds and every sweep's whole sample, campaigns or
not (the user, 11-26): a fresh seed's finding may be an old fault or a
recent landing's, which no head answers for at the gate. A campaign is
rounds of a tree's campaign pair, `campaign-<tree>`, over the binaries
of the layers that replay whose sweeps take their cases through skein's
seam. Each round has a campaign seed, printed before it runs, and each
case's seed comes from that seed, its test and its number alone, so a
round replays from its seed and commit, and a case replays alone from
its own seed. A failing case names its test and its seed, at the gate as
in a campaign. A campaign replays each failing case alone before it
reports it: one that passes alone doesn't replay, which is a finding
against its world (section 1). A campaign's findings go in its report,
for the user to route.

**The user's doubling of 10-22 is provisional.** Every test-time budget,
ceiling, guide and harness deadline is twice its earlier value. This also
applies to test-cost guides quoted by earlier implementation plans; their
recorded measurements and decisions remain historical records. Product
timeouts, including a test's settings that prove timeout behaviour, keep
their values. Common per-test guides quoted by those plans are:

| Guide before the doubling | Provisional guide |
|---|---|
| 20 ms for a unit test | 40 ms (20 ms before the user's doubling of 10-22, provisional) |
| 0.1 s for an in-memory world test | 0.2 s (0.1 s before the user's doubling of 10-22, provisional) |
| 0.3 s for a joint world test | 0.6 s (0.3 s before the user's doubling of 10-22, provisional) |
| 0.5 s for a focused world test | 1 s (0.5 s before the user's doubling of 10-22, provisional) |
| 5 s for a fuzzy test | 10 s (5 s before the user's doubling of 10-22, provisional) |

CPU budgets and wall hard limits are separate (8.1). Every run of the
focused and fuzzy suites reports their CPU by tree and by each layer it
ran, beside each layer's budget, per-test reference and ideal
(`tools/tiers/README.md`), and its elapsed wall time; the gate
reports them for both suites. The guides above are each layer's per-test
references there, a tree's testing document setting its own where it has
one, and the gate holds them (8.1). The three questions in 8.1 govern a
budget missed, including whether a randomized test belongs in the fuzzy
suite. Raising a budget is the user's decision, not a fix.

**A binary is a process.** The focused and fuzzy suites run each test
binary's tests in one process, one at a time; binaries run in parallel
(`tools/tiers/README.md`). A process costs some milliseconds before a
test checks anything, and more for a large binary, so starting one per test
would spend most of a suite's budget on starting. **A test leaves the
process as it found it:** its threads, descendants, files, working
directory, environment and allocated memory, so that the next test starts
where it did. The slow tiers run a test per process. A test that cannot yet
leave its process as it found it runs in a process of its own, by the
nextest override that puts it in the test group `process-of-its-own` (`tools/tiers/cli.md`), with its reason beside
it, until its cause is repaired.

Nextest, which runs the slow tiers, starts without its double spawn
(`NEXTEST_DOUBLE_SPAWN=0`) wherever the gate or `tools/tiers/run` starts it:
nextest otherwise starts each test through a process of its own first, which
doubles a test's start and guards only a terminal's job control, which a gate
never uses. Cases of one behaviour that each cost little (a golden value per
type, a refusal per limit, a check per source file) are rows of one table
test, which checks its rows in order and names the first that fails, where
it stops, since nothing catches a panic (`programming-model.md`, 10.4); a group of rows takes
a test of its own only to share the work across threads. A test is cheaper by
its algorithm first: a fixture built once per test, not per case; a lookup by
key, not a scan; the library's own searches, which run optimized in
unoptimized builds, rather than a loop over bytes.

**What a test costs the suite.** In the focused and fuzzy suites a binary's
process costs about 3 ms on the development machine before its first test
checks anything, more for a large binary, and the run pays it once per
binary, or a few times for a binary split across the lanes; a test adds its
own work and little else. A process of the slow tiers costs the same for each
test. A fixture is built per test, since a test leaves nothing behind for the
next: a fixture many tests share is cheap to build, or a constant, and cases
of one behaviour stay rows of one test.

**A tool is not the code under test.** What a test runs to check a
repository rather than the code it ships (a check of the sources' names,
a generator that a drift test runs) may be built optimized: that hides
nothing the tests check, and it costs what it does, not ten times that.

**A test reads its paths when it runs,** as all of the repository's code
does (`CODING.md`, 1). It finds its package, its tree,
its workspace, its package's binaries and the target's scratch space through
`skein_scratch::paths`, which reads what cargo and nextest set when a test
runs, never with `env!`: a path compiled in names the worktree and
prevents sharing a test executable between worktrees or machines. A library that other packages' tests call
finds its files from its tree's root, since the running package is
theirs. A library that another repository's tests use keeps its
compile-time path, named with this reason among the repository step's
exceptions (`tools/repository-step/README.md`): at run time it could
not find its own checkout, and cargo's checkout of the pinned revision
has the same path in every worktree.

**A slow test is understood, never hidden.** Most tests do no I/O and
are bound by the CPU, so a slow one has a cause in the code under test
or in the test: a scan where a lookup would do (O(N) where O(1) or
O(log N) would), hidden I/O, a sleep, setup repeated, data copied or
encoded again. The cause is found with a profile and fixed where it
is. Build settings never stand in for that fix: test builds stay
unoptimized, dependencies included, the tools above aside. An optimized
copy of skein or smith beside the gate's would also be built again at
each dependency update. A per-crate override
(`[profile.dev.package.<crate>]`) is allowed for one hot leaf crate
alone: a profile must show a cost no test can avoid, and the user
signs it off; a comment beside the override
cites both. Dev and test builds carry no debug information and no
symbols (`[profile.dev]`'s `debug = false` and `strip = "symbols"`;
dependencies since the user's 10-25, every crate since the user's
12-16): a test executable, linked anew in every target directory,
keeps its code and data alone, about half its size, and no test's
speed or result changes. A panic's report still names its file, line
and column; a backtrace shows addresses alone. A profile, never a
routine step, is taken on a build made for it, with
`CARGO_PROFILE_DEV_DEBUG=line-tables-only` and
`CARGO_PROFILE_DEV_STRIP=none`.

A fuzzy test lives beside its world and uses that world's settings,
random ones included. When a fuzzy seed fails, at the gate or in a
campaign, the bug is fixed and its case pinned at the gate, in the
lowest tier that shows it (section 9): as a scenario if it shows
behaviour worth naming, among the sweep's pinned seeds where the gate's
configuration reproduces it, or else as a scenario running its case in
the configuration it failed under. A drawn agent's case is pinned as its
capture, the script of answers it drew, keyed by request, since its seed
draws another agent once its generator changes
(`temper/docs/design/draft/misbehaving-agents.md`, 4.4). A finding that
cannot be fixed yet is replayed by an ignored test until it is: its
`#[ignore]` reason names the work that fixes it, and its owner runs it
until then. Where its sweep must go on meanwhile, the sweep takes the
narrowest exclusion its world reads.

**An escape widens its world.** An escape is a fault found outside the
worlds, in a deployment, by a live run or by a person, that the nearest
fuzzy world's draws couldn't reach. Its repair fixes the fault, pins its
case in the lowest tier that shows it, and widens that world's draws so
that the fault's kind is drawn: a menu body, a kind in a family, a
reference to an earlier id, a wake. The repair's change names the world
and what it now draws, and the widened sweep passes at the gate on the
fixed code. A pinned instance guards one shape; the class's next
instance comes on another seed or in a neighbouring shape, which only a
widened draw reaches, and campaigns then explore it.

### 8.1 CPU budgets, wall hard limits and the repair rule

Every tree's focused and fuzzy suites, and each slow tier (browser,
process, live and real), have a CPU budget and a wall hard limit. A test's
provenance (who wrote it, or why) is never a tier.
A slow tier's rule holds wherever it runs: after landing, through
`tools/tiers/run`, or in anyone's own run. Slow tiers never run in the
gate. **The focused and fuzzy suites' CPU budgets are judged at the merge
gate,** in the layers it runs, those that replay and the repository's
checks: a layer over its budget there is red. The real loop's and end to
end's layers keep their figures in `tools/tiers/budgets.toml`, which the
real pairs' runs after landing report as warnings, never red, until a
draft of their own sets those runs' budgets
(`temper/docs/design/draft/test-budgets.md`, 11; `tools/tiers/README.md`); until then the real pairs have no wall of their own but the focused
profile's backstop. A campaign is no tier and has no budget of its own: a round of
its pair reports each layer's CPU against its tree's fuzzy ceilings, as
warnings, never red, since a round runs a process per test and its cases
draw other work than the gate's seeds, so the gate's figures are a
comparison. Its pair has no wall of its own but the focused profile's
backstop until the user sets one, and a campaign's envelope, in rounds
a day per tree, and its builder are the user's figures too
(`temper/docs/design/draft/fuzzy-campaigns.md`, 5.3 and 5.5). A delivery check on a
builder that keeps main's ledgers judges the delivery as the gate will
and refuses it there, so a goal hears it before its pull request (the
user, 11-17). Every other run (a delivery check without them, a
builder's own, anyone's) prints the same comparison as a warning naming
the layer, its figure and its budget, since another machine's CPU, or a
busy one's, isn't the gate's (the user, 11-16; `tools/tiers/README.md`).

**The budget is CPU seconds:** user plus system time of the tests'
processes, descendants included, summed per suite (a tree's tier):
measured per test in the slow tiers, where each test is a process, and per
process in the focused and fuzzy suites, where a binary's tests share one
and a test's CPU is measured only in a process of its own, after the
suite (`tools/tiers/README.md`). The focused
and fuzzy suites' budgets are by layer: each tree has one for each layer
it has in each suite, and the repository's checks one of their own, in
`tools/tiers/budgets.toml` (`tools/tiers/README.md`). They started at
the CI builder's gate figures of 11-16 plus a tenth, and beside each is
its ideal, reported, never enforced. The user sets budgets from measured numbers. Until a
slow tier's CPU budget is set, its existing figures stand.
Live tests have budgets on the same terms.

**A layer's budget at the gate only falls.** The figure in
`tools/tiers/budgets.toml` is the user's ceiling. The gate holds the
lower of that ceiling and the layer's lowest figure at main since the
ceiling was last set, plus a tenth and at least a second: after each
landing a budget falls to its layer's figure at main plus that, where it
is lower, so what a repair wins is kept and the next change can't spend
it, and nothing raises a budget by itself. The gate runs the packages a
change reaches and takes the others' figures from a ledger of main's, so
each layer is judged whole. A layer over its budget is the change's red
where main is within it, or where the change adds more than the noise, a
twentieth of the layer at main and at least a second, main's figure for
each binary the median of its last three landings'; otherwise the red is
main's, as a failure the base has too is. The red names the binaries
that grew and their tests (`tools/tiers/README.md`). **Budget
moves down the pyramid with the tests a change places lower** (section
9): a line beside the budgets moves CPU seconds from one layer's budget
to that of a layer below it, in any tree, and the gate checks that it
goes down and applies it to the ceiling and the held budget alike. A
move up is a raise (`tools/tiers/README.md`).

**Each test is held to its reference at the gate,** its layer's per-test
guide (section 8); for now a test past it is a warning there, and the
gate's budgets warn until its runs show few warnings (the user, 11-19). A new test, one main's ledger lacks, is run alone after
the suite, in a process of its own, and stays within its reference, or is
red. An existing test stays within the larger of its reference and half
again its own CPU at main: its wall in the shared run flags it, past twice
its figure at main and at least 50 ms over it, and a flagged test is run
alone at the head and at the base and judged by the two figures. That
tolerance holds because a test does the same work at every run (section
10): one whose CPU swings past it on the same code is a defect, repaired
at its cause, never by a line. A test
may pass its reference by a line beside the budgets giving its figure and
why. The line is the user's figure, as a budget is: a change never adds
or raises one, and the gate refuses a change that raises any figure there
(the user, 11-18; `tools/tiers/README.md`). It still counts in its
layer, so a reason never raises a budget. A delivery check with main's ledgers
judges its tests so too, a flagged one by the ledger's figures alone,
since it builds nothing at its base; every other run judges nothing alone
(`tools/tiers/README.md`).

**Every test binary is in one layer,** a tier of section 2, since a
process runs one binary's tests and its CPU is the binary's:
`tools/tiers/layers.toml` places each, and a boundary check keeps it
whole (`tools/tiers/README.md`). A crate's own tests are step tests by
rule; each owner's codec drift, fuzzing and memory tests sit in its world,
placed by that table as any binary is. The repository's own checks are a
group of their own. A binary whose tests span two tiers is split, or
takes the higher one until it is. What its tests check places it, never
their cost (the first question below).

**The wall hard limit is a backstop,** set per tier above its budget;
the merge gate's wall for the focused and fuzzy suites is the exception
below. A test or run that passes it is stopped and reported **starved**: a
warning, never red on that account. The run stays green on that account
and lists its starved tests. Failures already observed (an assertion, a
protocol breach or a bad exit) stay red; exceeding the CPU budget stays
red too. A test not run because the run stopped is unobserved, never
passed. Starved warnings are watched as a hint that the machines are
short of CPU; a test repeatedly starved with little CPU used is examined
as a possible hang. Hard-limit expiry needs no measured runnable
starvation; within that limit, harness deadlines keep 2.10's rule.

**At the merge gate, the focused and fuzzy suites' wall is red.** Each
has a wall limit at the gate, 270 seconds focused and 215 seconds fuzzy:
the longest of the CI builder's gate runs of 11-16, plus a quarter (the
user, 11-16). The gate passes them to its runs in
`.config/gate/walls.toml` (`tools/tiers/cli.md`). A run past its
limit is stopped and rerun once. Past it again, it is red, unless the
gate was starved: its own cgroup recorded full CPU or io stalls (the
kernel's pressure accounting) for at least a quarter of the run's wall.
The quarter is a first figure: the gate's report gives each run's stall,
and the figure follows them. A starved run stays the warning above, its
tests unobserved. The limit catches what CPU can't see: a test that
sleeps or waits on the real clock, tests a test group holds to one at a
time, and a process so long that the other lanes wait on it. Everywhere
else, each profile's `global-timeout` in `.config/nextest.toml` is three
times the gate's limit, 810 seconds focused and 645 seconds fuzzy, a last
resort for builders that may be busy (the user, 11-16), and its expiry
stays starved. The wall limits aren't ratcheted, since a selection's wall
says nothing of the whole suite's: they change by the user's word alone.
With the real loop and end to end out of the gate, its runs wait on no
real io, and their limits are the user's figures for the new runs, set
from those runs' walls; until the user sets them, 270 and 215 seconds
stand (`temper/docs/design/draft/test-budgets.md`, 7).
A harness's own deadline keeps 2.10's rule.

**Over budget is red,** at the gate for the focused and fuzzy suites'
layers it runs and wherever a slow tier runs, but the real pairs' and
the campaign pairs' layers, which warn (above). Its repair starts by reading this
strategy in full, as the red says; then it asks these questions, in order:

1. **Does the test belong to this tier?** Use the tier definitions in
   this strategy and the tree's testing document. If it does not belong,
   move it to the tier it belongs to. What it checks decides its place,
   never its cost: moving a test to escape a budget is raising it and
   stays forbidden.
2. **If it belongs, can it be made faster?** Find an inefficiency in the
   code under test or in the test: O(n) where O(1) would do, needless
   complication, or a missing cache at some level. Fix that cause.
   Faster means the same checks for less. Checking less in any form is
   raising the budget too, and stays forbidden: a lower sample, fewer
   seeds, cases, commits or assertions, a shorter story, a test removed,
   merged away or ignored. That is the third question's.
3. **If neither, what does the user decide?** Take the measurements to
   the user; the user decides. No role decides it on the user's behalf,
   neither the change, nor its goal, nor the milestone or party above
   it.

**Checking less is red too,** at the gate, where it can see it: a test
kit's count of checks done (store checks, seeds, mutations) below main's,
unless a reason line says why (`tools/tiers/README.md`). A test main
ran that the change's run doesn't is a note, not a red, so tests may be
renamed, merged or moved freely. A cut the gate doesn't see is still
forbidden. A change may give itself a reason only when the loss answers
no budget: the tested code is gone, another test already makes the same
checks, or a move to the tier the check belongs to. A loss made to fit a
budget is the user's, whatever kind would fit, and no role writes its
reason.

## 9. Where a failure is fixed

- **In the lowest tier that shows it.** A failure found end to end, in
  the real loop or in a simulated world is reproduced lower down, where
  it replays and where the cause is closest, and fixed there. The lower
  scenario stays, as its regression test.
- **In skein, when it comes from skein.** A service's tiers stand on
  skein's and do not retest the kit. A failure in a service's world that
  comes from io, a machine or the simulator is reproduced in skein's own
  tier and fixed in skein.
- **A disagreement between the simulator and the kernel** is a
  conformance bug: the suite first, then the simulator (section 5).
- **What a service finds missing in skein** is added to skein, with the
  service as its first user and first test.

## 10. A test's shape

How a test is written, at every tier. Each rule has a name, by which a
design, a task or a review cites it, and none of them restates it.

- **One behaviour per test.** A test is named for what it shows, in
  about eight words, and its expected value is a literal or a named
  size, never computed by the code under test. Cases that expect
  different outcomes are tests of their own; cases of one behaviour that
  each cost less than a test's process are rows of one table test
  (section 8).
- **Rows carry data.** A table test's rows hold its inputs and expected
  values, and one body checks every row alike. The body never branches
  on a row's label, nor compares it: rows that need different code are
  different behaviours, and different tests.
- **The setup the assertion reads.** A test builds what its assertion
  reads, and nothing more, and asserts nothing on the way: a
  precondition worth checking is another test's behaviour. A test that a
  compaction carries no guard does not first check that an ordinary
  prompt carries one.
- **A setup written once.** When two tests of a file open with the same
  three lines or more, or a test types a fixture, a setup, an
  expectation or a literal of three lines or more that its file or the
  crate's shared fixtures already hold, those lines are written once, as
  a named function that takes what differs, and called. Copies already
  landed, in files a change does not otherwise touch, stay as they are.
- **Named fixtures and sizes.** A story's parties, tasks and connectors
  are named fixtures, never bare numbers. A size, a count or a limit in
  a test is a named constant, with the derivation of its value beside
  it: the code's own constant, the fixture's content, or the design's
  section. A bare number, or a sum of them (`host_tools + 4`), is a size
  nobody can check.
- **No number depends on the checkout's path.** A test whose expected
  number counts a path (a size in bytes, a worst case, a length) lays
  each path it uses at its bound, or measures it at its bound, so that
  the number is the same in every checkout, at any depth. In temper's
  forge-setup, the owned example's minima moved with the scratch
  directory: 32 bytes in one worktree, 8 in another.
- **The same work at every run.** A focused or fuzzy test does the same
  work each time it runs the same code, so its CPU changes only with the
  code beneath it, and within the gate's tolerance, half again its figure
  at main (8.1). What it would draw from entropy (a key, a nonce, a
  random choice) it draws from its seed or takes from a fixture; it
  waits on no clock it doesn't own; it blocks rather than polls while it
  waits; and it provokes a race a fixed number of times, never until it
  wins. In temper's box-shell, a test that generated a 3072-bit RSA key
  from the kernel's entropy took 0.08 to 0.40 s alone on the same code,
  and failed the gate at random (11-18). A test whose CPU swings so is
  repaired at its cause, as a flake is.
- **A bound's two sides.** A limit that refuses is tested at the bound,
  which holds, and one past it, which is refused, each in a test or a
  row of its own. A limit an assertion guards is tested at the bound,
  with what was used against its price: one past it is the assertion,
  which no test triggers (`programming-model.md`, 10.4).
- **A recorded stream edited as records.** A test that alters a
  recorded stream (a transcript, an event log, a summary) parses it,
  changes the records it means to, and asserts how many it changed. It
  never edits the text (`str::replace`), which, once the text moves,
  changes nothing and says nothing.

A rule of this section that a script can test becomes a check in the
repository's gate when an owner's check of a diff finds it broken a
second time, and the check's message names the rule. In hearth's
render, constant-index reads, one-row tables,
`let [x] = … else { panic!(…) }`, `.first().expect` and the names
`actual` and `observed` were each a grep.

## 11. Later

Adopting the one-process collector for a caller's focused and fuzzy
steps is a separate change, tree by tree (`tools/tiers/README.md`).
The gate and after-landing runs then measure suite CPU per process;
outcome checks alone establish no saving or budget margin. Per-test CPU
within a shared process remains unmeasured (8.1).
