# The core: its vocabulary toward the root

## 1. Its vocabulary toward the root

### 1.1 What it hears

- **from the store,** through the root: the answers to its loads, by the
  store's port (2.4); the records restored at a restart; that the loading it asked for
  is done. It does not hear commits' answers: the journal does (../root.md,
  section 4), and feeds back what the core asked to resume after one;
- **from hosts:** a host's hello with its slots, what it hosts and its
  agent's bounds; turns, with the messages a run refused, calls, answers
  and facts of runs; notices relayed from a run's agent, a source
  limited (with how long until its limit resets, where its LLM provider
  gives that, which the core makes a time on its clock as it hears it)
  or refused, or a generation unauthorized (../accounts-sources.md, 2); each
  program source's login on a worker, which follows its hello and which
  its half checks (`fleet.md`); a host lost or back;
- **from parties:** sign-ins and their ends, a credential to mint for an
  identity the application's server verified (../people/README.md, section 3);
  keyed requests, each one operation or a compound request of several
  (../people/acts.md, 1); reads, and watches opened and closed (`views.md`);
- **from accounts' protocol:** a generation granted, a failure, a
  sign-in's address for the client that asked and its subject once
  signed in, a revocation's outcome, the component closed
  (../accounts-sources.md, 2, and ../accounts.md, 5);
- **from the application,** through its root: each generation of an
  application's credential granted (`README.md`, 6.1); a project's period begun,
  saying when the next begins if its source knows. The core keeps no
  calendar, infers no cadence and schedules nothing of its own
  (../authority-budgets.md, section 1);
- **from connectors,** each by number, in the contract's terms, by the
  connectors' port (2.5; ../connectors.md, section 2): answers to what it
  asked, and what each says unasked: resources' roles and kinds of hold;
  pools' slots; effects' descriptions; verdicts; procedures' step
  decisions and waits; outbox outcomes; classified news for subscribers;
  adoptions; drift; a restart step done; and acts in the deployment's
  name;
- **from itself:** an output it asked to resume once released (1.2), and
  its children's timers, through `fire`.

### 1.2 What it asks for

Each request the core makes says which of three it is:

- **part of the decision:** a record saved or erased, which goes into
  the decision's commit; and its asks of connectors, each a judgement, a
  notification or an operation that ends later (2.5), which the root
  hands to the connector named within the decision;
- **held:** what must wait for the decision's commit to be durable: an
  assignment, a message relayed to a run, a cancel, an acknowledgement,
  an answer to a call or to a party, a load (so that it sees every commit
  before it; 2.4), an outbox entry to make, a resumption of the core's own; and
  a party's read's answer and a watch's delivery, behind the last commit
  made (`decisions.md`, 1.2);
- **now:** what decides nothing and shows nothing durable: a run's text
  streamed to watchers, the answer to a run's read, a host's refusal
  before anything was admitted.

The root keeps each as the core said (../root.md, section 3); the journal
releases held ones in order, and the conformance world checks that
nothing held left early (../testing.md, section 5).

### 1.3 Decisions and hand-offs

A decision is a route through several children and connectors, completed
within one step of the root's (skein/docs/foundation/programming-model.md, 4.5):

- **One event in,** from the root.
- **Hand-offs out and back:** the core asks a connector, through the
  root, what only the connector can say (a description, a verdict, a
  member's holdings), and the root hands the connector's answer back
  within the decision; a notification needs no answer, and an operation
  that ends later is answered whenever it ends (2.5). Hand-offs are
  bounded per decision and acyclic: the core never asks a connector
  something whose answer needs another of the core's answers.
- **One end:** the core says the decision is complete, and the root
  accepts it into the journal (../root.md, section 3).

What must first wait for a load, a read or a host is a state of its own
(a task preparing, a brief gathering), and its decision is made in the
step its last answer arrives.

### 1.4 The usual routes

- **Sibling routes finish within their decision.**
  `sibling_routes_drained` requires every sibling continuation to finish
  before the core returns its decision, so a later entrance cannot split
  the decision's writes. The core world holds this under load in
  `jig-core-world`,
  `route_orders::a_wide_route_finishes_within_its_decision_before_a_later_entrance`.
- **A task's generated requests finish within its decision.**
  `task_routes_drained` requires the requests a task route generates to
  be routed before that decision ends. The core world holds this in
  `jig-core-world`,
  `route_orders::a_task_route_finishes_its_generated_requests_within_its_decision`.
- **A party's continuation finishes within its decision.**
  `party_routes_drained` requires the people route's continuation and
  answer to stay in the decision that admitted the request. The core
  world holds this in `jig-core-world`,
  `route_orders::a_people_route_finishes_its_continuation_within_its_decision`.
- **The fleet's follow-ups finish within their decision.**
  `fleet_routes_drained` requires the fleet route's generated follow-ups
  to finish before that decision ends. The core world holds this in
  `jig-core-world`,
  `route_orders::a_fleet_route_finishes_its_follow_ups_within_its_decision`.

| What arrives | Route | Then |
|---|---|---|
| a run's turn | fleet (fenced) → tasks (the inbox taken) → authority (spend) → views | commit; the turn acknowledged |
| a run's call to an engine tool | fleet → authority (the check) → tasks or notes | commit; the call answered |
| a run's call for an effect | fleet → the connector describes it → authority, its judges asked → the connector keeps it | commit; answered when made, or past its deadline |
| a run's call for a read | fleet → authority (the grant) → the connector serves it | answered now; nothing committed |
| a run's answer | fleet → tasks (result checked, task closing or idle; the messages it refused or left unread stay, and wake it by its policy) → authority (spend); what it left → its connectors | commit; acknowledged; effects made |
| a procedure's step | its connector → authority (each effect, its judges; each batch) → tasks | commit; effects made; tasks started |
| a connector's news | classified by the connector → tasks (inboxes, wakes) | commit; due tasks run, procedures step |
| an outbox outcome | its connector → tasks (settled; closing advances) | commit |
| a party's request | people → authority (their role and pool; a budget given `AsAllowed` resolved; a deadline given as a span made a wall) → tasks | commit; the party answered, with what an `AsAllowed` budget was given |
| a party's compound request | people (one project, within operations per request) → for each operation in order: authority, one pool counted across them → tasks | one commit, or none; one answer: all made, or the first operation refused and why |
| a project made (a party's `MakeProject`, or the deployment's act) | people (the maker an owner of the deployment) → the core (the name in shape and free, a configured policy, room; the next number) → authority (the policy copied) → people (the maker its owner) → tasks (its first period, with no next start) | commit; the maker answered; the root hears the project made |
| a task due | tasks → authority (the run may start) → brief, with its connectors gathering, and its transcript's current window loading → tasks (claim, with its inbox's messages for the start) → fleet (place) | commit the claim; assign |
| a task closing | tasks → its connectors (release) | commit; releases made |
| a goal or any task in its subtree changing | tasks → every enclosing goal’s projecting connectors, including a nested tracked task’s own | commit; whole plans and milestones made |
| a project's period | authority (its spend within the policy) → tasks (the period's funding opened; recurring tasks' batches; standing allotments renewed) | commit; tasks started |
| a timer | its child | as its child says |

- **A run's call is decoded, then fenced** (`decoding.md`, 2 and 3). The
  engine's protocol layer decodes a call as it arrives; the fleet admits
  it only from its task's live attempt; the core routes jig's own as the
  rows above say, and a staged call's connector takes it up
  (`../../protocol/channel/owners.md`, 1.3; ../root.md, section 5). No domain parses a
  call's input.
- **A budget given `AsAllowed`** is resolved by authority as the batch is
  admitted (../authority-budgets.md, section 1). A pool's amount left is a live
  number only the core holds, which no client could read and send back
  without racing. The task keeps the amount, and the answer, a party's or
  a run's, says what was given.
- **A compound request is one decision** (../people/acts.md, 1): the route
  above runs once per operation, in order, within one step of the root's,
  and its hand-offs are bounded by its operations (`README.md`, section 7).

## 2. The engine

What a root calls: `Engine`, the core behind its free functions, and its vocabulary, `Event` and
`Request` (`temper/docs/design/draft/jig-domain-api.md`, 4.1 and 4.5). Everything crosses a port:
the store's (2.4), the connectors' (2.5), the start's (2.6), the hosts' (2.7), and the parties',
the accounts', the application's and the engine's own continuations (`peers.md`). Section 1 says
what the engine hears and asks for; what the core decides with inside is its own (2.3).

### 2.1 Its functions

- **`Engine`** holds the core and nothing else. `Engine::new(config, connectors, limits)`, its
  `connectors` a `&[Declaration]` (`../connectors.md`, 2), builds it as `Core::new` does, refusing
  what that refuses, and refuses a start whose declarations don't hold. Both refuse with
  `StartProblem`. It returns the first of these that fails, taking each declaration in the order
  given (its connector, then its resource kinds, then its effect kinds), then each configured
  connector, then the total:
  - `StartProblem::Declared { connector }`: a declaration's connector is not among
    `config.connectors`, or is declared twice;
  - `StartProblem::ResourceKind { connector, kind }` and `StartProblem::EffectKind { connector,
    kind }`: a connector declares one kind twice;
  - `StartProblem::Undeclared { connector }`: a configured connector has no declaration;
  - `StartProblem::HoldKinds { limit }`: the declarations' resource kinds together are more than
    `tasks.hold_kinds`, the tasks child's table.

  ```rust
  // jig-domain-contract: the crate's root, beside `Declaration`
  pub enum StartProblem {
      Membership(jig_domain_link::Problem),   // the workers' membership, as the link refuses it
      Declared { connector: Connector },
      ResourceKind { connector: Connector, kind: u16 },
      EffectKind { connector: Connector, kind: u16 },
      Undeclared { connector: Connector },
      HoldKinds { limit: u32 },
  }
  ```

  `StartProblem` is the engine's own, beside the declaration it judges; `jig-domain-link`'s
  `Problem` keeps the workers' cases alone (`Workers`, `WorkerName`), which the link's
  `Membership::new` refuses and the engine carries whole as `Membership`. Why its own: a
  declaration is the engine's, which the worker link never reads, and the link sits below the
  contract, so the link's error can't name what the contract declares. Built, the engine has
  installed every declared resource kind's rule in the tasks child, before anything is restored,
  and keeps the effect kinds, by which it judges each description (`../connectors-effects.md`,
  1.1). No root, kit or world installs hold kinds: the core's step takes no `tasks::Event::Kinds`
  from outside, and one given is a fault.
- **`step(engine, env, input, out)`** takes one input as one decision and appends its outputs to
  `out`, in the order the core made them, each by its mark and its port: its loads as
  `Request::Held(Peer::Store(..))` at their place (2.4), its asks of connectors and what it releases
  to them by the connectors' port (2.5), its writes as `Request::Write` (2.6), what it says to a host
  by the hosts' port (2.7), and the rest by the peer it is for (`peers.md`).
- **`fire(engine, env, timer, out)`** fires one due timer the same way, as the core's `fire` does.
- **A decision's end, by the engine.** A root's decision steps the engine more than once, each
  connector's answer going back in (2.5), so the root says when its hand-offs are done:
  `finish(engine, env, out)` asserts that no judgement is outstanding (2.5) and appends what the
  decision's end owes, the goals' projection feeds and the watch endings, which the root routes
  in the same decision, calling `finish` again until it appends nothing; then `seal(engine,
  wrote, out)` appends the deployment's header, a `Request::Write` of the core's numbers, when
  the decision wrote anything (`wrote`: the root's, its connectors' or the engine's writes) or
  the numbers changed, and nothing otherwise: the last write of a decision that writes
  (`decisions.md`, 1.4).
- **What the engine owes now** is its own timer, `Timer::Advance` (the draft's 4.1: the engine
  acts without an input only at a timer). While the engine is not idle and not stopping, `due`
  answers it once no other timer is due, under either `Admit`, and `next_deadline` answers
  `now`; `fire` of it makes the fleet's next placement or relay resumed, deletions advanced,
  loads and reads waiting for room resumed (`decisions.md`, 1.3). While it stops, the
  root's decision is `finish` and `seal` alone (`../root.md`, 3).
- **Why `finish` and `seal` are two.** A root calls `finish` at each point its hand-offs run dry,
  routes what it appends (connectors' projections answer, and write), and calls it again; only
  after the last does it know what the decision wrote, which `seal` needs.
- **`reclaim(engine)`** at the iteration's reclaim point (`skein/docs/foundation/programming-model.md`,
  2 and 5.2) frees the children's retired slots. Their unread facts stay: only tests read or
  discard them.
- **`due(engine, now, wall, admit)` and `next_deadline(engine, now, wall, admit)`** keep today's
  timers, clocks and admission: `now` is the engine's clock and `wall` the wall's, since a
  sign-in expires on the wall. `Admit::All` admits every timer, as the core's `due` and
  `next_deadline` do; `Admit::Finishing`, while the root holds new work back, at its watermark
  (`../root.md`, 3) or, in temper's root, while its byte budget is full, admits only a timer
  that advances admitted work, as `finishing_due` and `next_finishing_deadline` do
  (`jig-domain-core/src/routing/timers.rs`). A task's activation is one of these timers,
  `Timer::Activate`, which starts new work (`preparation.md`, 2).
- **`idle(engine)`** says the engine has nothing to do until an input comes or a deadline passes
  (`temper/docs/design/draft/jig-domain-api.md`, 4.4): it owes no finishing (`finish` and `seal`,
  `../root.md`, 3). While the core is not stopping, its fleet has nothing ready to resume (a
  placement counts only while the core is not settling), no deletion is ready to advance,
  and no read waits for room its read lane now has (`decisions.md`, 1.3). What waits for a peer's
  answer (a load, a host's record, a connector's answer) or for a deadline
  leaves it idle. Not idle, the engine has a decision to make now; a root makes it by firing
  `Timer::Advance` (`../root.md`, 3). The core's broader quiescence, nothing in flight at all, stays the core's own: no root, kit
  or world outside `jig-domain-core` reads it but through the access (2.3), and none reads the
  core's finishing or its fleet's readiness to choose a decision.
- **`class(input)`**, of the vocabulary, says which of three admission classes an input is,
  `Class::Taken`, `Class::New` or `Class::Public` (`../root.md`, 3; the draft's 4.4):
  - **`Taken`:** what finishes admitted work: the store's inputs, a continuation, what a root
    gives back for a host, a host's record but a call and an ask, a party's unwatch and
    acknowledgements, the application's stopping and settling, and a connector's answers;
  - **`New`:** new external work: a party's sign-in, act, read or watch, a host's call or ask, the
    application's acts and periods, and what a connector says unasked that starts work;
  - **`Public`:** a party's public read, admitted under the public watermark.

  Each case keeps today's admission: what `new_work` answers false is `Taken` and true is `New`,
  but a public read, which is `Public` (`peers.md`, 1 to 4). A port whose input a root may hold apart from `Event` gives its own class by the same
  rule,
  `party::In::class`, `application::In::class`, `host::In::class` and `host::Hosting::class`, which
  `class` reads. These are the only admission classes: no engine input answers a `new_work` of
  its own, and `jig-domain-link` keeps no class, its `LinkUp::new_work` read by `host::In::class`.
  A timer keeps its `new_work`, since `due` and `next_deadline` admit timers by `Admit`. A
  connector classes its own events by the same rule, `Class` being the contract's
  (`../connectors.md`, 2), so a root's admission has one arm per child (`../root.md`, 3).
- **Where they live.** `Engine` and the functions are the `engine` module of `jig-domain-core`;
  `Event`, `Request`, `Peer`, `Admit` and `class` are the same module of
  `jig-domain-core-vocabulary`, which re-exports `Class` from `jig-domain-contract` and which the
  core's re-exports whole (`README.md`, 3). The core's
  crate root re-exports the engine's functions with `Event`, `Request` and `Peer`, so a root
  writes `core::step` and `core::Request::Write`
  (`temper/docs/design/draft/jig-domain-api.md`, 11); a port's own enums keep their names inside
  its module (`store::In`, `party::Out`).

### 2.2 Event and Request

- **`Event` by peer, `Request` by mark then peer** (`temper/docs/design/draft/jig-domain-api.md`,
  4.2 and 5). `Event` is `Store`, `Connector`, `Host`, `Hosting`, `Party`, `Account`,
  `Application` and `Resume`; `Request` is `Write`, `Ask`, `AskApplication`, `AskDecided`,
  `Held(Peer)` and `Now(Peer)`, its peers `Store`, `Connector`, `Host`, `Hosting`, `Party`,
  `Account`, `Application` and `Resume`. Each output keeps the mark the core gives it (1.2), and
  the root keeps it (`../root.md`, 3).
- **Two asks beside `Ask`,** each answered within the decision:
  - **`AskApplication(JudgeEntrance)`:** where the declarations say `judges_entrances`, the
    application judges a party's role or settings act before the engine admits it, answering
    `application::In::EntranceJudged` (`peers.md`, 5.2): its rule over jig's roles and settings,
    which no connector owns.
  - **`AskDecided(connector, requests::Ask, CallPart)`:** a staged call decided but not yet
    rendered (`requests::Disposition::Decided`), with the part the engine keeps of it
    (`executors-tools.md`, 1), so its connector renders that decision (`decoding.md`, 7); the
    part is the engine's, which the contract can't name.
- **Skein's names** for a step machine's input and output (`skein/docs/foundation/programming-model.md`,
  3), so an application's author meets the same two words in jig as in every machine they write
  (`temper/docs/design/draft/jig-domain-api.md`, 4.1).
- **The core makes them itself:** each route of the core appends the engine's `Request` at its
  place, by its mark and its peer, and takes the engine's `Event` by its port; no vocabulary of
  the core's own is converted into them (2.3).

### 2.3 The core behind the engine

- **The core's own types are its own.** What its step and its children make for themselves (a
  child's event, its own continuation, the work it drains within a decision; `continuations.md`) and the host work
  the hosts' module turns into the hosts' port (2.7) are private to `jig-domain-core`. No crate
  outside it names one, steps or fires the core, or calls an entrance of the core's (its start's
  phases, `restore`, its reads', its resumption, its decision's end): a root, a kit or a world
  steps the engine by its ports, fires its timers and ends its decisions by 2.1's functions,
  and sets up what it tests as a peer would, by the ports, but through the tests' access below.
- **A host's work keeps its place.** What the hosts' module translates with its own state (an
  assignment, a refusal, a relay or an acknowledgement kept for after a commit, a busy call) it
  translates once the step's outputs are final, at its place among them, so outputs the start
  refuses change no host's state, as today.
- **No root reads the core.** The engine keeps no access to it: what a root, its connectors and
  its pages decide or show of jig's state comes in the ports' values (`peers.md`, 1 and 5.2), and
  what a connector its root translates needs numbered, seeded, reserved or owned, the engine
  gives by the connectors' port (`peers.md`, 5.1). A root knows that it stops or settles from
  what it gave the engine, where the start stands and why it was refused from the application's
  port (2.6), and its clocks from its own `Env`.
- **The tests' access** to the core is `../testing.md`, 4's: exclusive, behind a test-only gate.

### 2.4 The store's port

The engine's loads take one shape (`temper/docs/design/draft/jig-domain-api.md`, 5.1): one
output, a load, held, and one input, its answer, typed. What a load is for is the engine's
alone: a root carries the load to its store and the answer back, and reads neither.

```rust
// jig-domain-core-vocabulary's engine::store, re-exported along the same path by jig-domain-core
pub enum Out { Load { load: Token, range: Range } }      // Peer::Store, held
pub enum In { Loaded { load: Token, result: Answer } }   // Event::Store, always taken

pub enum Range {
    Record(Key),                             // one of the core's records, by its key
    Proposal { task: u64, proposal: u64 },   // a task's proposal, from its retained history
    Window { task: u64, from: (u64, u32) },  // a task's current transcript window, from its first turn
    Notes(notes::Range),                     // a page of notes
    Read(Box<reads::Range>),                 // a party's or a run's read
}

pub enum Answer {
    Rows(Rows),
    Cut { turn: TurnRecord, bytes: u64, more: bool },  // a window's turn past its page's room
    Failed(Failure),
}

pub enum Rows {
    Records { records: Box<[Record]>, more: bool },
    Turns { turns: Box<[TranscriptRow]>, more: bool },
    Read { rows: Box<[reads::Row]>, next: Option<reads::Position> },
}

pub enum Failure {
    Busy,                       // the store had no room for it, and kept nothing
    Gone,                       // a read's range is no longer there
    TooLinked { joins: u32 },   // a read's first row needs more joins than the read's bound
    TurnProblem { task: u64, attempt: u64, turn: u32, owner: Box<tasks::TaskRecord>, why: reads::TurnFailure },
    Unread,                     // a window's first turn not found, or a frame past pages already given
                                // unread or refused: ends the load and discards those pages
    Failed,                     // the store could not read it
}
```

The engine's own enums gain the port (2.2): `Event::Store(store::In)`, and `Request::Held(Peer)` with
`Peer::Store(store::Out)`. The start adds its cases to both, and the store's writes (2.6).

- **Held, always.** Every load leaves as `Request::Held(Peer::Store(Out::Load { .. }))`, released
  once every commit made before it is durable, so that it sees them (`decisions.md`, 1.3). The
  root holds it as it holds any held output, gives it to its store once released, and gives
  each answer back as `Event::Store(In::Loaded { .. })`, which it always takes (`../root.md`, 3).
  The core's own steps queue each load as the engine's `Request::Held(Peer::Store(..))`, at its
  place among their other outputs (2.3).
- **One token per load,** unique among the engine's loads in flight and the load's until its
  last answer. A `Window` is answered page by page, in the order its turns are read, each page
  but the last with `more`; every other range by one answer, whose `more` or `next` says only
  that rows remain past it, for the engine to load if it wants them. An answer whose token names
  no load in flight is dropped: what waited on it has gone first (`decisions.md`, 1.3).
- **What each range is answered with:**
  - `Record`: `Records` holding the record, or none where the store has none; or `Failed`.
    These are the engine's records loaded by key: an ended task, a party's read position over
    an ended conversation, a decided proposal or escalation (`../../protocol/store/keys.md`).
  - `Proposal`: `Records` holding the history record that keeps the proposal, which the store
    finds through the task's live record and the position it keeps of the proposal, or none; or
    `Failed`.
  - `Window`: `Turns`, each turn with its text as the protocol layer renders it, or `Cut`, a
    turn past its page's room, alone in its page, with its fields, its transcript empty and its
    length (`executors-transcripts.md`, 1; `../../protocol/store/transcripts.md`, 3); or
    `Unread`, its first turn not found or a frame past the pages already given unread or refused
    (`../../protocol/store/transcripts.md`, 3). `Unread` ends the load and discards the pages
    already given (`executors-transcripts.md`, 1). `Failed` also ends the load.
  - `Notes`: `Records` holding the page's notes records, `more` if any remain past it; or
    `Failed`.
  - `Read`: `Read`, the page's rows, each with its joins, and the position the next page
    begins at; or `Busy`, `Gone`, `TooLinked` or `TurnProblem`
    (`../../protocol/store/loads.md`, 3). A read answered `Failed` ends as one answered
    `Busy` does: the store could not serve it now.
  - An answer its range cannot have is read as `Failed`.
- **Paced by the engine** (`decisions.md`, 1.3): no root answers for room, and none keeps a
  load waiting for one.
- **In the order given.** The engine routes each answer in the step it is given, as one
  decision, and keeps none for a later step, so its store answers keep the order the root gives
  them. A root that keeps work of its own in progress between steps gives a store answer after
  the work before it (`../root.md`, 5, `store_answers_fifo`). A load's place among the held
  outputs keeps it behind those held before it, and a callback the journal releases to the
  engine comes back at its place in the release order (`../root.md`, 5,
  `prior_held_delivery_dispatched`).
- **Nothing stored or sent changes.** The port is an in-process value between the engine, its
  root and the store's routing (`../../protocol/store/README.md`, 3); the records and keys it
  loads are the store's as they are, and no wire carries it.
- **Why one answer for every load:** the engine knows what each load is for, so a root needs no
  arm per load and keeps no flag for one, while the reasons stay typed. A window is the one range
  the store pages by itself, so its later pages keep the load its first took and wait for no
  commit, and a window of any length loads once begun.

### 2.5 The connectors' port

What the engine asks a connector, what the connector says, and what is released to it after a
commit, each in the contract's values (`temper/docs/design/draft/jig-domain-api.md`, 6.3 to 6.5;
`../connectors.md`, 2). A root routes each by the connector's number and reads none.

```rust
// jig-domain-contract: the crate's root
pub struct Connector(pub u16);   // a connector's number in its application
pub enum Ask { Lifecycle(lifecycle::Ask), Resources(resources::Ask), Effects(effects::Ask),
               Topics(topics::Ask), Parts(parts::Ask), Procedures(procedures::Ask),
               Projections(projections::Ask), Settings(settings::Ask), Requests(requests::Ask) }
pub enum Up  { Lifecycle(lifecycle::Up), Resources(resources::Up), Effects(effects::Up),
               Topics(topics::Up), Parts(parts::Up), Procedures(procedures::Up),
               Projections(projections::Up), Settings(settings::Up), Requests(requests::Up),
               Act { key: [u8; 16], act: Box<ops::Act>, carried: Option<ops::Carried> } }
pub enum Released { Make { entry: u64 }, Answered { key: [u8; 16], outcome: ops::Outcome } }
```

The engine's own enums gain the port (2.2): `Event::Connector(Connector, Up)`, the mark
`Request::Ask(Connector, Ask)`, and `Peer::Connector(Connector, Released)`.

- **Three kinds of ask.** Each case of a capability's `Ask` is one of three, as
  `../connectors.md`, 2 lists them:
  - a **judgement**, answered by its connector within the decision that asked it, by an `Up`
    naming it (a description, a verdict, a member's holdings, settings judged, a public
    document);
  - a **notification**, answered by nothing (keep, drop, a subscription done, a step made);
  - an **operation that ends later**, answered by an `Up` naming it whenever it ends, in any
    later decision, the engine keeping the state that waits for it across a restart too, as it
    does today (catching up, releasing a deleted project, settling a closing task's effects,
    projecting a goal, gathering a party's document or a task line's parts, which a connector
    may read from its store first, the core keeping the watcher or the read that waits for them,
    as `temper/docs/design/draft/jig-domain-api.md`, 6.3 has it; deciding an application's
    request, which may need held work first, a load, a setup or a forge read, the core keeping
    the pending request until it is decided). Planning a run's brief and gathering or cutting
    its sections can end later too, but the engine keeps their state only until a restart, when
    the preparation begins again (`briefs.md`, 1.4).
- **The decision's assertion, over judgements alone.** Each judgement asked is outstanding until
  its connector answers it. At the decision's end, which a root marks by `finish_decision`
  (2.3), none is outstanding: the engine asserts it, as it asserts its routes' invariants. A
  notification needs no answer and an operation that ends later may end in any decision, so
  neither is asserted. An answer that names nothing outstanding is taken as the core takes it
  today: its route judges it, keeping or dropping it.
- **Asked only about what it declared.** Lifecycle is asked of every connector. An ask the core
  makes of every connector goes only to those that declare the capability: resources' (a
  resource kind), effects' (an effect kind), projections' (`projects_goals`) and a run's plan
  (`plans`, `preparation.md`, 3). Every other ask
  goes to the connector its subject names: a settings kind's, a part kind's, a requirement's
  judge, a resource's or an effect's owner, a procedure's executor, a topic subscription's
  connector, an application request's. So a connector that declares no kind of a capability and
  owns none of its subjects is never asked about it, and its step matches those asks in an empty
  arm (`temper/docs/design/draft/jig-domain-api.md`, 3.3).
- **What a connector says up** names its subject, as today's events do, less the connector's
  number, which `Event::Connector` carries. Some of it the core took from the roots as its
  children's events, which the engine now makes itself: a closing task's holds released (the
  tasks child's `Settled`), a procedure to step again (`WakeProcedure`), a resource read afresh
  (`ReadAfresh`); and a catch-up's stage done reaches the core's start as the roots' call did.
- **An act in the deployment's name.** `Up::Act` is a connector's act under a key of its own
  (`../people/acts.md`, 3), checked as any party's. Its answer, once its decision is durable,
  is released to that connector as `Released::Answered` under the same key, not to a reply token.
  An act the application makes itself crosses its own port (`peers.md`, 3).
- **Released after the commit.** `Released::Make` is an outbox entry to make
  (`../connectors-effects.md`, 1.2), held as any `Peer` output. The
  root gives each released one to its connector as `Released`, after the commit
  (`../root.md`, 9).
- **Admission keeps today's classes.** `Event::Connector` is admitted as the event it replaces is
  today (`Event::new_work`): an answer finishes admitted work, and what a connector says unasked
  (news, drift, a resource's role, a pool's slots) is new work, until one class per input
  (`temper/docs/design/draft/jig-domain-api.md`, 4.4).
- **What a root says for a connector it translates in the root,** its marks, effects started,
  projections settled, waits and news, and its operations on jig's work, crosses this port too
  (`peers.md`, 5); the application's admission table, providers and models' catalogue cross the
  application's (`peers.md`, 3).
- **Nothing stored or sent changes.** The port is in-process, between the engine, its root and
  the connectors; no record, key or wire changes.
- **Why by capability:** a connector's author reads only the capabilities it takes part in, and
  a root needs one arm per connector, not one per ask, since it never reads what an ask is
  (`../root.md`, 5). Why judgements alone are asserted: they are the only asks the decision
  waits for; asserting more would forbid the operations that already span decisions.

### 2.6 The start through the ports

The engine runs its own start (`restart.md`): the core's script keeps its phases and their order,
and each phase's exchange is a port's (`temper/docs/design/draft/jig-domain-api.md`, 5.1 and
5.5). No root serves a phase, picks one, or calls the script's entrances.

```rust
// jig-domain-core-vocabulary's engine::store, beside 2.4's cases
pub enum Out { Load { load: Token, range: Range }, Switch }     // both held
pub enum In {
    Loaded { load: Token, result: Answer },
    Opened { pending: bool },                       // the store has opened: the start begins
    Switched,                                       // the generation switched, or none was pending
    Fill { bytes: u64 },                            // the store's fill, as each commit is answered
    Census(Box<documents::deployment::StoreCensus>),// the store's census of its keyspaces
}
pub enum Range { /* 2.4's */ Start { ranges: Box<[RestoreRange]>, after: Option<Cursor> } }
pub enum Rows { /* 2.4's */ Start { items: Box<[Item]>, next: Option<Cursor> } }
pub enum Item { Record(Record), Missing { record: Key, target: Key } }
pub struct Cursor { pub interval: u32, pub after: Box<[u8]> }   // the store's place, read by it alone
pub enum Write { DropTranscript { task: u64 }, DropHistory { task: u64 },
                 CopySettingsRevision(u32), Save(Record), Erase(Key), Wires }

// jig-domain-core-vocabulary's engine
pub enum In { Store(store::In), Connector(Connector, Up), Resume(Resume) /* and 2.2's others */ }
pub enum Out { Write(store::Write), Ask(Connector, Ask), Held(Peer), Now(Peer) }
pub enum Peer { Store(store::Out), Connector(Connector, Released),
                Application(application::Out), Resume(Resume) }
pub struct Resume(pub Token);   // the engine's own continuation; the root reads nothing of it

// jig-domain-core-vocabulary's engine::application
pub enum Out {
    Numbered { commits: u64 },                  // the journal's numbering, restored at a start
    Start { phase: Option<Phase> },             // each phase as it begins; none once decisions open
    Refused { phase: Phase, failure: Failure }, // the start refused (restart.md, 4)
}
```

`Write` is the core's `Write` moved into the store's port, named along its old path too, and
gains `Wires`, the start's mark. `Event::Fill` and `Event::Census` leave `Event` for the store's
inputs. `Phase`, `Failure` and `RestoreRange` are the start's (`jig_domain_core::start`).

- **It begins at the store's open.** `Event::Store(Opened { pending })` begins the start, once and
  before any other input, at the step's wall time, the start's time (`restart.md`, 3); the store's
  routing gives it when its store has opened, as the roots' restart event does today.
- **Each phase, said as it begins:** `Request::Now(Peer::Application(Start { phase: Some(phase) }))`,
  and once `Open` is done and each connector asked to catch up, `Start { phase: None }`: decisions
  are open. A root keeps the last it was told, for its admission and its reports.
- **The engine's own loads** are the store port's held loads (2.4), one page each, of three walks:
  `LoadCore` loads `RestoreRange::LIVE` whole, `LoadInbox` the census the core builds of its
  inbox (`[Census(..)]`), and `Sweep` `[People]`. The first page is asked with `after: None`, and
  each next one with the `next` its page gave, once the page's items are taken; a page with no
  `next` ends the walk. The store's routing answers each with `Rows::Start`, its items in the
  store's order (`../../protocol/store/loads.md`, 2), at the bounds it pages by. The engine
  restores each `Record` in order, takes each `Missing` as the start's missing link (`restart.md`,
  3), and sweeps the people rows as the script says, a row whose erase commits waiting for that
  commit's continuation before the next, and the next page waiting for the rows of its own. A
  start load answered otherwise (a refused page, a store that could not read it, an answer its
  range cannot have) leaves the start where it is: the engine asks nothing more of it, and the
  root stops with the store's cause, as today (`restart.md`, 4).
- **The journal's numbering.** The stored deployment header, restored, says
  `Request::Now(Peer::Application(Numbered { commits }))` in the decision that restored it. The root
  applies it once that decision is accepted, before it accepts another, with
  `Journal::restore_numbering(commits)` (`skein/docs/design/runtime/lib.md`, 11), so what the
  journal holds, the next page's load among it, keeps its place. Nothing commits before it.
- **Each connector, by its lifecycle.** At `RestoreConnector { connector }` the engine asks that
  connector `Ask::Lifecycle(lifecycle::Ask::Restore { interests })`, an operation that ends later,
  naming each interest the engine restored for that connector, its task, topic and subscription
  number, so the connector joins them to its own rows, and the
  phase ends when the connector says `Up::Lifecycle(lifecycle::Up::Done { stage: Restored })`.
  The connector loads its own records (`../connectors.md`, 14). What it says up meanwhile is its
  phase's: an adoption (`lifecycle::Up::Adopted`) or a resource's role (`resources::Up::Resource`),
  taken as restored report state that decides nothing, as `restore_resource_role` takes a role
  today, a role the engine cannot take refusing nothing; its settings' defaults and its own changes at the start, `settings::Up::Defaults`; and a stored value of
  its kinds it cannot hold, `settings::Up::Unfit { kind, scope, number }`, which refuses the start
  as `Failure::Application` with `ApplicationWhy::Shape`. A `Done { stage: Restored }` from
  another connector or outside its phase is dropped. The catch-up after the opening stays as it
  is (2.5).
- **The switch, every start** (`restart.md`, 2): `Request::Held(Peer::Store(Switch))`, held so that
  it leaves after every commit before it, and `Event::Store(Switched)` ends the phase. The store's
  routing answers `Switched` at once when its store had nothing pending, as the test service and
  temper's root do today; a rehearsing root keeps the switch and answers nothing, so its start
  stays at `Switch`.
- **The wires, a write:** the decision `Wires` commits carries `Request::Write(Write::Wires)` beside
  its continuation, and the store's routing saves the start's wires with it
  (`../../protocol/store/records.md`, 3). A root that saves the deployment's header with each
  writing decision counts it a write.
- **Its continuations, by `Resume`.** Each commit the script asks for leaves as its writes and
  `Request::Held(Peer::Resume(resume))`; the root feeds it back as `Event::Resume(resume)` once the
  journal releases it, always taken, and the script goes on from it. A cold start drops one held,
  as the journal's volatile state goes, and one the engine does not hold is dropped.
- **A refusal, once:** `Request::Now(Peer::Application(Refused { phase, failure }))`, the phase the
  start stopped in and its first failure; the engine takes no further start input, and the root
  stops as it does today.
- **The store's reports at any time.** `Fill` and `Census` are inputs of the port in every phase.
  Before the start's runs are adopted, the engine keeps the last of each and takes them as it
  adopts, the census first; after, at once. So no root holds them.
- **Stopping during the start** (`restart.md`, 5): told it stops, the engine asks no further phase
  and drops what its start loads, a `Switched` and a `Resume` bring.
- **What waits for the start stays the root's admission,** as today (`../root.md`, 3 and 8): it
  holds, or answers not ready, what it did before the opening, knowing the start's place from
  `Start`. Every input of the start is `Taken` (`class`, 2.1): `Event::Store` and `Event::Resume`.
- **The core's entrances are the engine's.** `start_begin`, `start_done`, `start_sweep`,
  `start_resume`, `restore`, `census`, `start_missing` and `restore_resource_role` are what the
  engine calls, and only the core's own tests call them (2.3); a kit or a world drives the start
  by the store's port, from the store's open, as a root does.
- **Nothing stored or sent changes.** The ports are in-process; the store's records, keys and
  pages, the wires' record and every wire stay as they are.
- **Why the engine:** each root served the phases in its own way (`ops`'s rows one at a time,
  the test root's and temper's by pages, temper's walks split), and with them the order the core
  owns. The engine paces its walks as it paces its other loads (2.4), and a root carries loads,
  writes and continuations it reads nothing of. Why `Write` moved: the wires are a write of the
  start, and the store's writes are the port's (`temper/docs/design/draft/jig-domain-api.md`,
  5.1). Why the switch is asked every start: a rehearsal stops at it, pending or not.

### 2.7 The hosts' port

Every host is reached one way, the engine's own slots too: by its link over the workers' channel
(`../hosts/README.md`, 3), through one port whose values are the link's, but for what the
protocol layer decodes as it arrives (`decoding.md`; `temper/docs/design/draft/jig-domain-api.md`,
5.2, 8 and 9).

```rust
// jig-domain-core-vocabulary's engine, beside 2.6's cases
pub enum In { /* ... */ Host(host::Channel, host::In), Hosting(host::Hosting) }
pub enum Peer { /* ... */ Host(host::Channel, host::Down) }
```

- **What a host says** arrives by its link, `Event::Host(channel, ..)`, in the order the workers'
  channel gave it: its hello, at the worker's position; what it says in the link's vocabulary,
  `LinkUp` (`jig-domain-link`; `../hosts/hub.md`, 1), as the channel decoded it; a call, an
  application's ask and an answer as the protocol layer decoded them (`decoding.md`); a mismatch,
  what the engine said that the channel could not send in the layouts the two sides agreed
  (`../../protocol/channel/layouts.md`); and its loss. `Channel` is the token the workers'
  channel names the link by. The wire does not change.
- **What the engine says to a host** leaves as `Peer::Host(channel, ..)`, held or now as the core
  marks it (`decisions.md`, 1.2): in the link's vocabulary, `LinkDown`, or as one of four values
  the engine's protocol layer puts into it, since they carry what the application and smith
  encode: a claimed run's assignment, a job's, a message, its words to be rendered, and a
  relayed call's answer; and, said below the hub's vocabulary, a turn or a part answered busy
  and a hello refused (`../../protocol/channel/records.md`, 2).
- **The engine keeps what its hosts' traffic needs kept:** each claimed run, once its root has
  put it together, until a host takes it, and a job's until its end is acknowledged; what its
  hosts sent, as the values they were decoded to, while the fleet fences them and a stray's until
  its adoption, counted among the bytes it holds (`Core::transcript_bytes`; `decoding.md`, 6);
  and the links that said hello. A message to relay, released once its commit is durable, comes
  back as its continuation, `Peer::Resume` (2.6). A turn or a part beyond the fleet's room it
  answers busy, and its host sends it again; an answer, a relayed answer and a message always
  have room, one per attempt or relay in flight. No root keeps a table for a host, translates
  its link, or steps the fleet.
- **What a root gives back** as `Event::Hosting`: the run it puts together as
  `Hosting::Assembled`, from the held `Peer::Hosting(Assemble::Claimed(..))`
  (`peers.md`, 4; `preparation.md`, 5); the answer to a call it renders, or finds busy;
  a recorded call's rendered bytes, which the engine keeps (`decoding.md`, 7); and an
  application's ask's answer (`../root.md`, 5).
- **A run's answer arrives decoded** (`decoding.md`, 5). The engine reads the host's ending, the
  class of a refused start, a failure's and a parked run's, or takes the end the application's
  protocol layer read, a finished run's result or its own reading of a failure, as temper's
  forge reads a review that could not judge (`temper/docs/design/domain/root.md`, 4). The
  application's part of an answer its connector keeps or forgets once the fleet hands the answer
  on or drops it. No answer is handed to the root to be read.
- **A staged read carries what it reads:** a call the protocol layer stages as a connector's
  read says the read's authority description beside it (`host::Decoded::Staged`'s `read`, none
  for any other call), and the engine checks it against the run's task as it takes the call,
  answering a refused read itself, error `refused`, before it asks the connector for it.
- **The engine's own slots** are a worker of its process: their hello on their link admits the
  engine's kind of host (`fleet.md`, 1), and nothing else tells them apart.
- **Admission:** a host's call or ask is new work. So are a root's run read,
  subscription and act that makes work (`Hosting::new_work`). Other host inputs and
  the root's assembled, answered, rendered, asked and decided cases finish admitted
  work, as does a root's act that makes no new work.
- **Why the engine:** the fleet's owner translates every link in `jig-domain-core`'s
  `engine::hosts` module. Each root routes one peer instead of carrying the fleet's vocabulary
  or stepping the fleet. Why the link's own values: they already cross every channel, so the
  port has its own only where decoding gives a call, an ask or an answer a meaning the link's
  lack (`decoding.md`).

## 3. Later

- **A claimed run put together as it leaves for its host** (`temper/docs/design/draft/jig-domain-api.md`,
  10 and 11): the engine would hold the host's assignment naming its connectors' parts, and the
  root's `assemble` take them as it goes into the journal, so that `Peer::Hosting`'s claimed run
  and `Event::Hosting`'s go (`peers.md`, 4). It waits for a workspace's plan to name the workstream its run
  continues, which temper's forge alone knows today and the fleet's start needs (2.7;
  `executors.md`, 1).
- **The tests' access** (2.3): kits and worlds setting up by the ports and seeded stored
  records, and driving by the ports alone, so that `test_access` goes.
- **The rest of a declaration** (`temper/docs/design/draft/jig-domain-api.md`, 6.2): its reads,
  topics, parts, procedures, symbols, settings and requests as kinds in the declaration, the
  settings and part kinds moving there from `Config` and the kept procedures' starts with them;
  until then the asks of those capabilities go to the connector their subject names (2.5). A
  start refused, too, for a kind its configuration names (a grant's, a requirement's, a
  template's symbol) that no connector declared, once reads and symbols are declared, since a
  grant's kind may be a read's. An effect kind's resource kinds, whether it is priced, and a
  resource kind's path shape wait for a check that reads them: the engine reads an effect's
  resources as names and its price as given.
- **Asks the core does not make** (`temper/docs/design/draft/jig-domain-api.md`, 6.3):
  each goes on the connectors' port (2.5) with the first connector that needs it.
