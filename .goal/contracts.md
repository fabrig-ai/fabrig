# The conformance kit answers jig's ports: contracts

The shapes this goal's changes share, binding while the goal runs
(`temper/docs/design/draft/design-economy.md`, 4.3). The lasting design is
`jig/docs/design/domain/testing.md`, 5 to 5.3, and
`jig/docs/design/domain/testing-fakes.md`, 1; nothing lasting cites this file.
`core` below is `jig_domain_core_vocabulary`, its engine's port values at
`core::engine::{store, host, party, application}`, and `Event`, `Peer` and
`Timer` the engine's.

## 1. The application's root: `Application`

In `jig/testing/jig-conformance/src/harness.rs`, replacing today's 26
functions. Ordinary Rust, as every world is.

```rust
pub trait Application {
    /// Its root.
    type Domain;
    /// Its scenario's configuration, kept for cold starts and fresh fakes.
    type Config: Clone;
    /// Its store, which the kit drives (section 3).
    type Store: Durable;
    /// Its systems' fakes and its protocol's stand (section 4).
    type Systems: Systems<Self>;
    /// Its root's input.
    type Event: Debug;
    /// Its root's released outputs, but the commits and the stop.
    type Output: Debug;

    /// A fresh root from the configuration.
    fn build(config: &Self::Config) -> Self::Domain;
    /// One input, or one commit's answer, as one of its decisions.
    fn step(domain: &mut Self::Domain, config: &Self::Config, clock: Clock, input: Input<Self::Event>);
    /// What its journal releases now, in its order: commits, outputs, its stop.
    fn release(domain: &mut Self::Domain, config: &Self::Config, clock: Clock)
        -> Vec<Output<<Self::Store as Durable>::Write, Self::Output>>;
    /// What it owes now without an input: a timer of jig's or a connector's
    /// come due, under the admission it keeps, or its own work held back.
    /// None: nothing until an input or a later deadline.
    fn due(domain: &Self::Domain, clock: Clock) -> Option<Self::Event>;
    /// Its iteration's reclaim point.
    fn reclaim(domain: &mut Self::Domain);
    /// Where one released output goes (section 2).
    fn peer(output: Self::Output) -> Played<Self>;
    /// One of the engine's inputs, as its root's event.
    fn event(input: core::Event) -> Self::Event;
}
```

- The declaration's line is `pub trait Application {` exactly, which the
  execution file's count 9 reads: the kit's generic items that name it
  (`Played<A>`, `Systems<A>`, `Fixture<A>`) take `A: Application + ?Sized`
  where they need it, so the trait carries no `Sized` bound.
- `Clock`, `Input<E>` (`Event`, `Committed(n)`, `Failed(n)`) and
  `Output<W, D>` (`Commit { number, writes }`, `Deliver(D)`, `Stop`) are
  today's.
- A change may add an argument a function needs (the configuration, the
  clock), and says so; it adds no function.
- **The start's reports:** a root releases the engine's
  `application::Out::Start` and `Refused` as it releases any peer's output,
  so that `peer` gives them to the kit; a root that also acts on them itself
  keeps doing so.

## 2. Where a released output goes: `Played`

```rust
pub enum Played<A: Application + ?Sized> {
    /// One of jig's peers, which the kit plays.
    Peer(core::Peer),
    /// The root's own continuation, stepped next as its journal released it.
    Back(A::Event),
    /// The application's own: `Systems::deliver` takes it.
    Own(A::Output),
}
```

- The kit plays `Peer::Store`, `Host`, `Party`, `Account`, `Application`
  and `Resume`, and observes `Peer::Hosting`, then gives it to
  `Systems::hosting`. `Peer::Connector` is the root's own: an adapter gives
  it back as `Back`; the kit panics on one, naming the adapter's mistake.
- A root that keeps the engine's resumption inside its own continuation
  (temper's start resume) gives it as `Back`, its own event; root-owned
  continuations and rendering stay on the root's own paths.
- An engine input the root has no event for (temper's: the resume
  token, `Hosting`, `Connector`, application inputs with no root
  equivalent) goes through a narrow test-only route in the adapter's
  `Application::event`, never a panic (the requester's ruling,
  2026-11-30).
- A root that answers the engine's switch itself where no generation is
  pending releases nothing then; one it releases is `Peer(Store(Switch))`.
- `ops`'s root keeps its typed host outputs at its release boundary, for
  conformance, so they reach `Application::peer` as `Peer::Host`;
  production's release and wire stay unchanged (the requester's ruling,
  2026-11-30).
- `temper`'s root does the same: its released host deliveries keep the
  engine's typed `host::Down::Message` (with its `tasks::Word` kind) and
  the settled relayed call (`host::Down::Relayed`, with its serial), so
  they reach `Application::peer` as `Peer::Host`. Today's rendering in
  `temper-engine-domain/src/link.rs` (`delivery`, `relayed`) moves,
  unchanged, to temper's service boundary: the same wire messages and the
  same behaviour. The kit and the engine's vocabulary don't change, and
  the kit rebuilds no answer from durable rows (the requester's ruling,
  2026-11-30, question 256818).
- An application whose world plays a party another way (`ops`'s joint
  world, a client over its bytes) gives that party's outputs as `Own`.

## 3. Its store: `Durable`, grown

Today's eight functions stay. Four join them:

```rust
pub trait Durable: Sized {
    type Write;
    // submit, tick, release_held, crash, fork, applied, idle, holding: as today
    /// Whether a generation is pending as the store opens.
    fn pending(&self) -> bool;
    /// One of the engine's loads, or its switch, carried to the store.
    fn ask(&mut self, out: core::engine::store::Out);
    /// The store's answers ready now, in the order it gave them.
    fn answers(&mut self) -> Vec<core::engine::store::In>;
    /// jig's rows and the commits not yet durable, with the application's
    /// connectors' evidence, for the referee.
    fn view(&self) -> crate::core::Store<'_>;
}
```

- While an adopter is not yet moved, a store it alone uses may leave the
  four to defaults that panic naming the store; the last change removes
  the defaults.
- A store the application asks for its own records (a connector's restore,
  temper's own pages) is asked through `Systems::deliver`, which holds the
  store.

## 4. Its fakes and its protocol's stand: `Systems`

```rust
pub trait Systems<A: Application + ?Sized>: Sized {
    /// Fresh fakes from the configuration and the seed: every run and every rehearsal.
    fn new(config: &A::Config, seed: u64) -> Self;
    /// One of the application's own outputs.
    fn deliver(&mut self, store: &mut A::Store, clock: Clock, output: A::Output)
        -> Result<Vec<A::Event>, Violation>;
    /// What the engine asks the application to put together or render for a host.
    fn hosting(&mut self, store: &A::Store, clock: Clock, assemble: core::engine::host::Assemble)
        -> Result<Vec<A::Event>, Violation>;
    /// A scripted worker's opaque call, to decode.
    fn call(&mut self, store: &A::Store, clock: Clock, call: Opaque) -> Result<Vec<A::Event>, Violation>;
    /// What its systems say unasked: news, faults, delayed answers.
    fn poll(&mut self, store: &mut A::Store, clock: Clock, ready: bool)
        -> Result<Vec<A::Event>, Violation>;
    /// What its fakes saw and its own durable evidence, in the referee's terms, in arrival order.
    fn observed(&mut self, store: &A::Store, clock: Clock) -> Result<Vec<Observed>, Violation>;
    /// A cold start: keep what was seen, drop correlation, reconnect.
    fn cold(&mut self, store: &A::Store, clock: Clock) -> Result<(), Violation>;
}

/// A scripted worker's call that isn't one of jig's operations or reads.
pub struct Opaque {
    pub channel: core::engine::host::Channel,
    pub run: Token,
    pub attempt: Token,
    pub name: Box<[u8]>,
    pub tool: Box<[u8]>,
    pub input: Box<[u8]>,
    pub writes: bool,
}
```

As the first change built it, `call` takes the scripted call's `number`,
`poll` a `ports` vector the kit takes in through its intake, and `observed`
the kit's `Peers`. Section 8 adds `ended`.

## 5. The scenario's data: `Fixture`

```rust
pub struct Fixture<A: Application + ?Sized> {
    /// Its store, holding the scenario's starting rows.
    pub store: A::Store,
    /// jig's evidence, configured from the core's configuration and the
    /// connectors' policy; its referee's policy is the scenario's.
    pub observer: crate::core::Observer,
    /// The scripted workers: each one's channel, slots and scripts.
    pub workers: Box<[Worker]>,
    /// The scripted parties: each one's identity and scripts; none where
    /// the world plays its parties another way.
    pub parties: Box<[Party]>,
    /// Given at each opening, but a period the store already holds.
    pub opening: Box<[core::Event]>,
    /// The accounts' component's grants.
    pub validity: Duration,
    /// The heap ceiling (`jig/docs/design/domain/testing.md`, 6, bounded).
    pub maximum: u64,
}
```

`Worker` and `Party` are the kit's descriptions over `jig_fake_workers` and
`jig_fake_parties`, as the first change defines them.

## 6. What a story calls: `Harness`

```rust
impl<A: Application> Harness<A> {
    pub fn new(config: A::Config, fixture: Fixture<A>, seed: u64) -> Self;
    pub fn with_trace(config: A::Config, fixture: Fixture<A>, seed: u64, enabled: bool) -> Self;
    /// The application's own input.
    pub fn send(&mut self, event: A::Event);
    /// An input to one of jig's ports, its evidence recorded before the root takes it.
    pub fn give(&mut self, input: core::Event);
}
```

- `peers` is the kit's `Peers`: the scripted workers and parties, the
  accounts' component, where the start stands, and jig's ledgers a story
  reads (assignments a worker took, the start's phases, the drained
  commits). `domain`, `systems`, `store`, `referee` and `trace` stay public;
  the rest of today's surface (`advance`, `crash`, `cut`, `fork_cuts`,
  `release_commits`, `iterate`, `drain`, `finish`, `check_store`,
  `store_checks`, `cold_snapshot`, `from_snapshot`, `outcome`) stays.
- `advance(nanos)` moves the clock alone; timers come from `Application::due`.

## 7. While the adopters move

`jig_conformance::legacy` holds today's `Application` and `Harness`,
unchanged, and what only they use, for an adopter not yet moved; the
shared adversarial scenarios run on both. The last change deletes it.

## 8. Scripted workers an application's runs need

Added 2026-11-30, for `ops`'s and temper's adoptions: their runs pick
their part from the assignment, resume across a cold start, wait for a
delegated task's result, and end with results only the application's
protocol reads (a verdict, a change, temper's pushed heads and copies).
The kit's scripted workers grow, in `jig_fake_workers`' own terms (it
names no task type), and the kit translates:

- **A script picks its assignments:** a script may name the assignments it
  takes by what the engine's `host::Down::Assign` carries (its `charter`
  number, or bytes its brief's or spec's words hold; the change building
  this picks the least that `ops`'s roles and temper's stories need); such a script is
  taken by every assignment that matches, a resumed one among them. One
  naming none is taken once, in order, as before.
- **A resumed run continues:** an assignment carrying a transcript resumes
  its script past the steps the transcript already holds, not from its
  start.
- **A wait for a result:** a step that waits for a message that is a
  delegated task's result (the word's kind), not any message; on a
  resumed run, a result among the messages its start carries releases it.
  The result it takes, delivered live, kept early or carried by the start,
  is what the run has read through (2026-11-30, for `ops`'s joint chat
  story): the run's next turn with no `read` of its own reports that
  message's name read, and so does its answer when it ends first; a turn's
  own `read` wins, and a plain wait reports nothing read.
- **An outcome the application reads:** a step ending the run with
  opaque bytes (`ops`'s verdicts and results). The kit makes the typed
  `host::Ended` with those bytes as the run answer's outcome and
  `end: None`.
- **The terminal is the kit's; the application adds its parts** (the
  requester's ruling, 2026-11-30): every scripted run's terminal, of any
  ending, is made by the kit's one scripted worker loop as a typed
  `host::Ended`, then given to an optional hook of the application's
  stand, which adds the application's parts (temper's: the forge fake's
  pushed head, a typed `Change` result as `end`):

```rust
// In Systems<A>, optional:
/// Add the application's parts to a scripted run's terminal the kit made.
/// Its event carries the terminal, with those parts, into the root; `end`
/// and `invalid` are the terminal's as the root takes it, for the kit's
/// evidence. Default: no parts, the terminal through `Application::event`.
fn ended(&mut self, domain: &A::Domain, store: &A::Store, clock: Clock,
    channel: host::Channel, ended: Box<host::Ended>)
    -> Result<Reading<A>, Violation>;

pub struct Reading<A: Application + ?Sized> {
    pub event: A::Event,
    pub end: Option<tasks::End>,
    pub invalid: bool,
}
```

  The kit records the ending's evidence (its completion, its terminal
  intents, from `end`) through its typed intake before the root steps
  `event`. `domain` is read only: temper's protocol reads its root's
  state as its service does. A story never gives a terminal itself.
- **A call of jig's own tools, by its bytes** (2026-11-30, for `ops`'s
  stories delegating and proposing batches the canned calls can't carry:
  procedures with connector, parameters and authority, mixed batches):
  `jig_fake_workers::Call::Tool { tool: Box<[u8]>, input: Box<[u8]> }`, a
  jig tool's name and its JSON input. The kit decodes it itself with
  `jig_protocol_tools::decode` (testing.md 5.1: a call that is one of jig's
  operations or reads the kit makes itself, decoded) and plays the decoded
  operation or read exactly as it plays the semantic calls: its typed
  intake, the run act's evidence, the same call-answer correlation. A
  decode problem is answered as the tool's error (`jig_protocol_tools::problem`);
  a tool that isn't jig's is the script's fault, a panic naming it.
  `Call::Opaque` keeps its meaning: relayed to the stand, never interpreted.
  No application's stand decodes jig's own tools.
