# The application's root

Provisional, 2026-10-07, revised 2026-12-01. What an application's
engine root is and does: the top-level domain every application on jig
writes, which composes jig's engine with the application's connectors and
its own child domains. It says what the root carries, the one shape
every root has, what jig asks of skein-lib's journal, how the root
routes, translates and puts outputs together, its part in restart and in
effects, and what it must never do. The engine is engine/README.md; connectors
are connectors.md. What is still open is listed in section 14.

## 1. In one page

- **The application owns the root.** skein's model nests step machines,
  and the top one is always the application's (programming-model.md,
  4.5). The root composes the engine, the application's connectors and its
  own child domains; the engine's own slots, if it runs agents in the
  engine, are a worker with a root of their own (hosts/README.md,
  section 3). It alone faces the application's protocol layer.
- **The root routes and translates; it never decides or orders.**
  Everything that makes jig's promises true (what commits together, what
  waits for a commit, the order of a restart, the check on every effect)
  is decided by the core or kept by the journal. The root carries it, in
  a shape that is hard to get wrong.
- **One shape** (section 3): admission before any child changes; one
  decision gathered from every child the event reaches; at most one
  commit; outputs out only through the journal.
- **The journal is skein-lib's** (section 4): a generic container that
  numbers commits, holds outputs until their commit is durable, and
  releases them in order. It is the root's only way out.
- **The owner keeps the value** (section 7). The root puts each output
  together from its owners' parts in the step it is decided: an
  assignment from the engine's part and the connectors' sections and
  items, a party's document of an application's subject from the
  connector that makes it.
- **Boilerplate, not judgement.** What is left to the application is
  which child an event goes to and the small total functions between
  vocabularies. A missing arm breaks the build. A wrong arm (an event
  routed to the wrong child, an effect's kind or resources mistranslated)
  is a bug the journal cannot see: the conformance world catches it
  where its scenarios reach, since every write and output passes through
  the journal, the fakes report what they observed in their own terms,
  independently of the root's translation, and its worlds generate kinds
  and names across connectors (testing.md, section 5). What no scenario
  reaches is the application's to test.
- **Copied, not invented.** `ops`'s root is the reference every root is
  copied from (section 12).

## 2. What a root is

```
<application>-domain        the root: the journal, routing, translation, putting outputs together
├── core                    jig's engine over its core (engine/vocabulary.md, 2)
├── <connector>…            the application's connectors (connectors.md)
└── …                       the application's own child domains
```

- **Its state:** its children's states and the journal. Between steps
  it keeps only what a child asked it to carry back (a token to resume,
  a staged call's typed request under its token: engine/decoding.md, 3),
  what it knows of the engine from its own inputs and the application's
  port (that it stops or settles, where the start stands, its clocks:
  engine/vocabulary.md, 2.3), and, in a root with work of its own
  between steps, its admission's queues (section 5). It has no records
  of its own in the store.
- **Its vocabulary** is what crosses the domain boundary, one enum per
  direction. In: the engine's `Event` whole, one variant per connector
  with that connector's own events, the store's answers to its commits,
  and the application's own entrances, which the root joins to a
  connector and the engine (section 5). Out: what the engine says to
  each peer, each connector's held and now outputs, the commit and a
  stop, each wrapped and none read but what `assemble` puts together
  (section 7).
- **Its children are siblings,** sharing no types (programming-model.md,
  4.5). `jig-domain-link` is a shared leaf value crate, like skein-lib:
  it owns the link's values (hosts/hub.md, 1), the checked `SourceName`, `Worker`
  and the immutable configured-membership minter among them, which the fleet,
  the hub and accounts share. It knows no fleet, hub or accounts state, and
  whoever reads its values names it: the hub, `jig-domain-host`,
  re-exports its link vocabulary (`LinkUp`, `LinkDown` and the values
  they carry), along its own paths, which its readers and the channel's
  generated translations name (hosts/hub.md, 1), and accounts its fact
  windows.
  `jig-domain-contract` is the other: the values the engine and its
  connectors exchange, below both and above `jig-domain-link` alone
  (connectors.md, 2). The engine knows each connector
  by a number the root gives it in configuration; each connector knows nothing
  of the engine.
- **No root above it.** In one process, an engine's root and its
  workers' roots stay apart, each under its own protocol layer, joined
  only by bytes over in-process addresses (`../protocol/service.md`,
  section 10).

## 3. The one shape

```
try_step(root, event):                                          ← before any child changes
    by its one class: the engine's `class` of its input, a connector's own `class` of its event
    taken: the store's answers, a released output, a completion of admitted work:   always taken
    new: new external work:  handed back while the backlog is at the watermark   (section 10)
    public: a public read:   answered busy while the backlog is at the public watermark
step(root, event):
    d = journal.decide()                        → a decision that cannot fail
    the event to its child: the engine's `step`, or the connector's
    while an output remains, at most `routes` of them:          (section 5)
        the engine's Write                      → d.push_write, wrapped
        the engine's Ask(connector, ask)        → that connector's step, as its Ask event
        the engine's AskDecided(connector, ..)  → that connector, as its Ask (engine/vocabulary.md, 2.2)
        the engine's AskApplication(..)         → the application's judge, its answer back to the engine
        the engine's Held(peer)                 → d.push_held(assemble(root, peer))   (section 7)
        the engine's Now(peer)                  → journal.now(assemble(root, peer))
        a connector's Up                        → the engine's step, as Event::Connector(connector, up)
        a connector's Write, Held, Now          → d.push_write, d.push_held, journal.now, wrapped
        when none remains: finish(engine) appends what the decision's end owes, until nothing
    seal(engine, wrote)                         → the deployment's header, if the decision wrote
    journal.accept(d)                           → at most one commit, to the store

iterate, after the step:
    store answers commit n  → journal.committed(n)
    store fails commit n    → journal.failed(n): nothing after it leaves; the engine stops
    journal.release(out)    → held outputs whose commit is durable, in order, within a bound:
                              Peer::Resume back to the engine, Peer::Connector to its connector
                              as Released, a connector's own continuation back to it, and every
                              other to the protocol layer
```

- **No outbound queue.** The root's entry points take the journal and no
  other way out: what leaves the domain is what `iterate` takes from the
  journal. A root cannot send a held output early without writing code
  to get around the journal.
- **Every request says what it is.** The engine and the connectors mark
  each output as part of the decision, held, or now (engine/vocabulary.md, 1.2
  and 2.2; connectors.md, 1). The root keeps the mark: a held output goes to
  `d.push_held`, a now one to `journal.now`. The door for outputs that
  decide nothing and show nothing durable is one call, so review finds
  every use. So a root has one arm per mark for the engine and one
  function per connector, each with one arm per mark, and reads neither.
- **The root holds the engine,** `jig-domain-core`'s `Engine`, and no
  `Core` (engine/vocabulary.md, 2). It builds it with `Engine::new`,
  from its configuration and one declaration per configured connector
  (connectors.md, 2), steps it with each input by its peer's port and fires its timers by the
  engine's `step` and `fire`, and asks `due` and `next_deadline` under
  its `Admit`. What comes back is by mark, then peer: `Request::Write` into
  the decision; `Request::Ask(connector, ask)` and `Request::AskDecided`,
  which it hands to that connector within the decision, and
  `Request::AskApplication`, which the application judges within it
  (engine/vocabulary.md, 2.2); and `Request::Held(peer)` and
  `Request::Now(peer)`, which it holds or gives at once, then sends by its
  peer, to its store, a connector as `Released`, a host, its own
  renderer, the clients' or accounts' component, its service, or back to
  the engine, each in the order the engine made it and reading none
  (engine/peers.md); the store's answers go back to the engine as `Event::Store`,
  always taken (engine/vocabulary.md, 2.4), and what a connector says up
  as `Event::Connector`, in the same decision (engine/vocabulary.md, 2.5). It
  ends each decision by the engine's `finish` and `seal`, makes the decision
  the engine owes by firing its `Timer::Advance`, and frees what retired by
  `reclaim` (engine/vocabulary.md, 2.1); it knows it stops or settles from
  what it gave the engine and where the start stands from the application's
  port. It reads nothing of the core: what it, its connectors and its pages
  decide or show of jig's state comes in the ports' values, and what a
  connector it translates needs numbered, seeded or owned the engine
  gives by the connectors' port (engine/peers.md, 1 and 5); what the engine
  owes it reads by `idle` (below).
- **Admission is all or nothing,** by a watermark (skein's
  programming-model.md, 7.1), and **each input has one class:** `Taken`,
  what finishes admitted work; `New`, new external work; or `Public`, a
  public read. The vocabulary's `class` says it of each engine input
  (engine/vocabulary.md, 2.1), each connector's own `class` of its events
  (connectors.md, 1), and a port's own `class` of an input the root holds
  apart from `Event`, so a root's `class` has one arm per child. What is
  `Taken` is always taken,
  so the backlog drains. What is `New` is admitted while the backlog, the
  journal's (`backlog()`) with the root's own work and queued store
  answers, is under the watermark; an event handed back changes nothing,
  and its sender keeps it and offers it again, as engine/decisions.md,
  1.1 says. The class is the contract's `Class`, which the engine
  re-exports as `engine::Class`; a root may keep it as a yes or a no, as
  temper's does (`temper/docs/design/domain/root.md`, 4).
- **Nothing is split.** No input mixes classes: where one observation of
  a system would finish admitted work and bring news at once, the
  connector's protocol layer delivers the two as two events, the
  settlement first, and the connector keeps the observation the news is
  judged against (connectors.md, 11; ../examples.md, 3.1 and 3.2). The
  settlement is taken at any backlog and the news waits as new work, so
  a root has no split, no class for a mix, and no baseline in an event.
  No route reserves room. Synchronous hand-offs finish within their
  decision, store answers keep arrival order, and a kept turn precedes
  its terminal acknowledgement (sections 4 and 5; programming-model.md,
  7.2).
- **Public reads come behind.** A public read, the public party's
  (people/public-reading.md), is `Public`: admitted only while the
  backlog is under the public watermark, below the one every other new
  work meets (section 10); at it, the root answers it busy itself, and
  it is never offered again, so load from signed-in parties refuses
  public reads first. The root counts no reads in flight: the clients'
  component bounds them (people/public-reading.md, 5), and the engine
  answers busy a read it has no room to hold. A root that serves none,
  as `ops`'s answers each busy, admits it as it admits new work. A
  public read loads nothing and its work is bounded
  (people/public-reading.md, 9), so engine completions and signed-in
  reads never wait on one.
- **One decision per event.** Hand-offs complete within the step;
  nothing of a decision is left for a later step but what a child holds
  in its own state, saying so (a brief gathering, a load awaited).
- **What the engine owes is its own.** `idle(engine)` says the engine
  has nothing to do until an input comes or a deadline passes
  (engine/vocabulary.md, 2.1): it owes no finishing, and its fleet has
  nothing ready to resume. The engine computes the finishing it owes, a
  pure, allocation-free answer: whatever `finish` would append (a
  projection's feed, a subject's change published, a watch's ending, a
  dirty header among them). Accepting a decision or hearing
  `Committed` does not itself discharge finishing. Work a child holds
  awaiting its next input is not actionable finishing, and neither is
  what waits for a peer's answer (a load, a host's record, a connector's
  answer) or for a deadline. Once its journal is idle, an open root
  makes a decision while the engine is not idle or a timer is due at the
  supplied clocks, a due activation first (below): a finishing one,
  `finish` and `seal` alone, while the core stops, otherwise the due
  timer, `Timer::Advance` when nothing else is due (engine/vocabulary.md,
  2.1). A
  due timer, including one refused admission, forbids omitting it. A
  root parks only once its journal, the engine and its own work are idle
  and no timer is due; reading no other query of the core's, it never
  makes a decision that cannot advance (engine/restart.md, 5 and
  engine/views.md; people/README.md, 3).
- **A task that comes due waits for the engine's timer.** The engine
  keeps it in its due set and activates the next one when the root fires
  `Timer::Activate`, which is due while the engine could start one now;
  the root fires it as any timer, under its `Admit`, so that a root
  holding new work back starts none, and it answers no readiness
  (engine/preparation.md, 2). A restart's due tasks wait the same way
  (`jig/docs/design/rails.md`, 1.4). The engine goes on with an
  admitted agent in that decision, loading the transcript window it names
  through the store's port when a load is free (engine/vocabulary.md,
  2.4; engine/decisions.md, 1.3), and plans and gathers its brief and its
  workspace with its connectors (engine/briefs.md, 1.4;
  engine/preparation.md, 3); the root takes no step of a run's
  preparation.
- **Released outputs addressed to a child** (the engine's continuation,
  a claimed run put together, a connector's entry to make, a connector's
  own continuation) are fed back to it as events, each as one more step
  of this shape.
  A released callback is always taken: no decision refuses it, so none is
  lost under load, and a callback's terminal acknowledgement follows the
  turn it kept.
- **Each root's order is its own, and stated.** Which released output
  goes first, and where a store answer waits, is each root's, written
  down as its tests (section 5), as the user accepted on 2026-11-29:
  `ops`'s root hands every released output to its protocol layer, which
  feeds the children's back; the test root steps a released callback
  within its release, before what waits at its door; temper's releases
  one held output at a time. Every root keeps section 5's predicates.
- **Completions pass held new work in arrival order.** The reference
  service's engine component's `passing()` (`jig-test-service`,
  `src/engine.rs`) permits admitted completions to pass a held call,
  stopping at the next new event; later records keep their order. The
  reference service holds this at the watermark in `jig-test-service`,
  `tests::engine::completions_pass_a_held_call_in_order`.

## 4. The journal

The journal is a container of skein-lib's (skein's `runtime/lib.md`), generic
over the writes and outputs it holds, as lib's queue is over its items.
It inspects nothing it holds. What jig asks of it:

- **Uncapped** (`Journal::uncapped`): its commits, held outputs and door
  grow as they fill. Its `backlog()` counts the commits made and not yet
  answered, the outputs held and those at the door, for the root's
  watermark (section 3).
- **jig's journal sizes** are `JournalSizes { commits, writes, door, release }`,
  owned by `jig-protocol-config` and `jig-test-domain`. `commits` and
  `writes` supply the store's commit edge; `release` bounds the held
  outputs released per call. The journal's containers are uncapped.
- **A decision:** a value, `#[must_use]` and not `Clone`, from
  `decide()`, that gathers one decision's writes and held outputs
  (`push_write`, `push_held`). It reserves nothing and cannot fail. The
  store's commit is an edge: it refuses a commit of more writes than its
  `Limits.commits.writes` (`sizes::Commits`, `../protocol/store/records.md`,
  4), and a decision past it stops the root.
- **At most one commit per decision,** numbered in order; a decision
  with no write makes no commit, and its held outputs wait for the last
  commit made.
- **Tags:** each held output carries the number of the commit it follows,
  so it is released only once that commit is durable.
- **The door:** `now(output)` leaves at once, in order with other now
  outputs, untagged.
- **Release in order,** a bounded number per call, so a step hearing the
  store does not release an unbounded group at once.
- **A failed commit:** nothing tagged with it or after it is released,
  and the journal reports stop.
- **A stop of the root's own** (`stop()`): a root that cannot go on stops
  its journal, and nothing held or at the door leaves again.
- **The subset:** generic types and lib's own containers, no traits
  defined, no closures (programming-model.md, 10.2).

## 5. Routing

- **Synchronous hand-offs finish before the next entrance.**
  `decision_work_finished` requires the decision's work queue to be
  empty before it is accepted. The core world holds this in
  `jig-core-world`,
  `route_orders::a_wide_route_finishes_within_its_decision_before_a_later_entrance`;
  the ops world holds the connector's whole route in `jig-ops-world`,
  `orders::an_application_route_finishes_before_the_next_entrance`.
- **Store answers keep their arrival order.** The engine's store
  answers (`Event::Store`) are routed in the
  order the store gave them, each after the work of the root's in
  progress before it and before any later store answer, including while
  new work waits at the watermark. The engine routes each in the step it
  is given and keeps none (engine/vocabulary.md, 2.4); a root that keeps
  work of its own between steps holds a store answer behind it, in a
  queue counted in its backlog, which is its admission (temper's,
  `temper/docs/design/domain/root.md`, 4; the test root's), and a root
  with no such work, as `ops`'s, keeps none.
  The core world holds this in `jig-core-world`,
  `orders::queued_read_answers_keep_their_arrival_order_under_load`;
  the ops world in `jig-ops-world`,
  `orders::store_answers_keep_their_arrival_order_under_load`, and for
  its connectors' reads in
  `orders::read_answers_keep_completion_arrival_order_under_load`;
  temper's engine world in `temper-engine-domain-world`,
  `orders::queued_read_answers_keep_their_arrival_order_under_load`.
- **A kept turn precedes its terminal acknowledgement.**
  The earlier released
  delivery is dispatched before the later acknowledgement, including
  callbacks addressed to a child. The core and ops worlds hold this
  under load in `jig-core-world` and `jig-ops-world`, each in
  `orders::turn_kept_precedes_terminal_acknowledgement_under_load`, and
  temper's engine world in `temper-engine-domain-world`,
  `orders::turn_kept_precedes_terminal_acknowledgement_under_callback_pressure`;
  the reference and test roots hold a resumed load's single release in
  their own tests, `a_resumed_core_load_leaves_once_in_held_order`
  (`jig-ops-domain`, `tests`; `jig-test-domain`, `tests::link`).
  A root's order of release may otherwise differ (section 3): each keeps
  these two.
- **An early account request follows the previous move's dispatch.**
  `dispatching_move` holds another early account request back until
  every stage of the previous move is dispatched. The accounts'
  component holds this in `jig-protocol-accounts`,
  `component::tests::a_move_finishes_its_remove_read_and_notification_before_forget`.
- **A sign-in's ending follows its own durable commit.**
  `ending_commit_durable` requires the ending's commit number to be no
  greater than the durable number before its secret is erased. Earlier
  durability cannot release a later ending. The reference service holds
  this under load in `jig-test-service`,
  `tests::clients::sign_in_endings_follow_their_own_commits_under_load`.

- **From the protocol layer:** each event goes to the child it is for:
  - the store's pages and restores to the core or to the connector whose
    range it is;
  - the workers' channel to the core, but for what a run's answer says
    it left on resources, which goes to the connectors that own them;
  - a run's call, decoded as it arrives (`engine/decoding.md`, 3), to the
    engine's fleet, which fences it; jig's own the engine routes, and a staged
    call's typed request, kept under its token for the connector it names
    until the engine takes it up or forgets it, goes to that connector
    (section 9);
  - clients' requests, reads and watches to the engine; a party's request,
    read or watch of an application's own object or subject the root
    joins: the connector it names prepares it under a token, and the
    engine's parties' port names it by that token; what the engine
    admits goes, as a hand-off, to that connector, which decides the
    request or makes the document (`../client/domain/contract/requests.md`, 3;
    connectors-facts.md, 1.5);
  - a connector's system's events and answers to that connector;
  - a timer to the child that armed it.
- **Hand-offs between children,** within one step: the engine's
  `Request::Ask(connector, ask)` goes to the connector it names, one arm per
  connector and none per ask, as that connector's `Ask` event; what the
  connector says up, an answer or what it says unasked (a step's
  decision, news, an outcome, a pool's slots, drift), goes back to the
  engine as `Event::Connector(connector, up)` in the same decision
  (engine/vocabulary.md, 2.5). The root reads neither. What the engine says
  of a procedure's step, the task it made, goes to the procedure's
  connector in the same decision, and is never dropped
  (connectors-procedures.md, 1.3). A brief's plan and its sections'
  gathering and cutting go by the same port (engine/briefs.md, 1.4), and
  so does a run's workspace, planned and gathered with its brief
  (engine/preparation.md, 3).
- **Settings of the application's kinds** (engine/settings-application.md, 1): a change's
  items of a kind go, as a hand-off within the change's step, to the
  connector the kind names, and its judgement back to the core; the
  core's word to keep or erase values, at a change's commit and a
  proposal's making and ending, goes to it in the same decision. The
  root routes by the kind's connector number, which may name any child
  of its own, and reads nothing of the values. A child of the
  application that needs a value reads it from the connector that keeps
  it, by kind, scope and number (engine/settings-application.md, 1).
- **A project made** (`people/acts.md`, 2): the core's word that it was
  made, released once its commit is durable, goes to the application's
  period source, which, keeping a calendar, says the project's periods
  from then on; the reference service's, keeping none, takes nothing
  from it.
- **To and from every host, by one port** (engine/vocabulary.md, 2.7):
  what a worker's link says goes to the engine as `Event::Host` by its
  channel, the engine's own slots' worker's too, and what the engine says
  to a host, `Peer::Host`, goes to the protocol layer: in the link's
  vocabulary to the workers' channel, and an assignment, a job's, a
  message or a relayed call's answer to be encoded on its way there. A
  claimed run the root has put together (section 7), a call's answer it
  renders or finds busy, a recorded call's rendered bytes and an ask's
  answer go back to the engine as `Event::Hosting`. A run's answer arrives
  decoded, with the application's reading of its end, and its parts are
  kept or forgotten as the engine says (`engine/decoding.md`, 5). The root
  keeps no table for a host and builds no fleet event: the engine keeps
  what its hosts' traffic needs.
- **The engine's own slots' root** (hosts/README.md, sections 3 and 4) is
  a worker's: it translates between its hub and `smith-inline-agent` with
  the functions every worker's root uses between its hub and either of
  smith's agent capabilities, since both speak smith's parent face; its
  protocol layer runs the agent's LLM completions on smith's LLM
  component, keeping each slot's result contract beside it
  (`../protocol/llm.md`, section 3), and decodes and encodes smith's
  payloads, which the root hands out to it (hosts/hub.md, 8).
- **Nothing is routed by content** beyond the variant: which child an
  event is for is in its type.

## 6. Translation

- **Small total functions,** one per pair of vocabularies, matching
  exhaustively, with no `_` arm, so a change on either side breaks the
  build in one place.
- **No translation between the engine and a connector:** both speak the
  contract (connectors.md, 2), which the root routes by number. A
  connector that keeps a vocabulary of its own translates at its own
  step's edge (`temper/docs/design/draft/jig-domain-api.md`, 14.1). What
  the root translates for a connector is only what no port of the
  engine's carries: a staged read's answer, which it gives the engine
  by the hosts' port (engine/decoding.md, 3), and what one of its
  connectors says for another, which it translates between them as
  between any siblings.
- **The hub's agent vocabulary,** in a worker's root, the engine's own
  slots' among them, is translated to smith's parent face and back, with
  the same functions whichever of smith's agent capabilities the root
  composes, smith's payloads among it by hand-out (section 5;
  hosts/README.md, section 4).
- **The store's vocabulary.** The root's `Key`, `Record`, `Write` and
  `Range` wrap the core's and each connector's: one variant per child.
  Its keys order first by child, then by the child's own order, so a
  child's ranges stay contiguous. The core's live families and each
  connector's are ranges of their own, which the engine and each
  connector load at a restart (section 8).
- **Configuration** is split the same way: the root gives each child its
  part, and the engine each connector's declaration (connectors.md, 2),
  which the connector gives from its own configuration, or the root
  states for a connector that keeps no table of kinds.

## 7. Putting outputs together

What leaves the engine is often made of parts that different children
own (model.md, section 5). The root puts each together in the step it is
decided, in one function, `assemble(root, peer)`, through which every
output the engine holds or gives at once goes on its way into the
journal: what names a connector's parts it puts together, and every
other peer it wraps unread.

- **An assignment:** the core's part is the claimed run, held as
  `Peer::Hosting(Assemble::Claimed(..))` (engine/peers.md, 4): the run,
  its attempt, its charter, its brief's sections in order with the
  core's text, its transcript's current window, its settled calls and
  the start's messages, or a job's spec and bounds. It names the
  connectors' sections and workspaces by connector and token. `assemble`
  asks each connector to hand over what it keeps under those tokens, a
  section no longer held going in as missing (engine/briefs.md, 1.4).
  Once the claim is durable and the journal releases the output, the
  root gives the whole back as `Event::Hosting(Hosting::Assembled(..))`.
  The engine keeps it and starts it on its fleet (engine/preparation.md,
  5; engine/vocabulary.md, 2.7). The root's protocol layer encodes it,
  with the parts the root keeps beside it, when the engine says to
  which host it goes.
- **A party's document of an application's subject:** the engine names
  it by connector and token (engine/peers.md, 1); `assemble` takes the
  document the connector made, and a watch's ending has the connector
  forget it.
- **An application's request decided:** the engine's answer names the
  connector and its token; `assemble` takes the connector's outcome kept
  under it.
- **A call's answer:** the engine's part (status, the effect's key, why it
  was refused) and, for an effect made, the connector's part (what it
  made), kept under the call's key; a call asked again is answered from
  its record (engine/decoding.md, 7).
- **A run's read's answer** is the connector's alone: the root gives it
  the engine by the hosts' port (section 6), which sends it out through
  the door; a party's read of a connector's document is held
  behind the last commit made (engine/decisions.md, 1.2).
- **A connector's result in a dependent's brief** is a section like any
  other.
- **A token the engine drops** (a brief abandoned, a call withdrawn) is
  dropped by its owner too: the engine asks the owner by the connectors'
  port in the same step.

The parts are taken in the step the output is decided, so nothing waits
in the root between steps; each owner hands over its part once.

## 8. Restart, from the root

The core runs restart as a script, and the engine serves its phases
through its ports (engine/restart.md, 4; engine/vocabulary.md, 2.6).
The root serves none of them. It:

1. gives the engine its store's open, `store::In::Opened`, as its first
   input;
2. carries the engine's start loads, its switch and its writes as it
   carries any of the store's (section 5): its store's routing pages a
   `Range::Start` load, answers a switch over a store with nothing
   pending at once, and saves the start's wires with their decision; a
   rehearsing root keeps the switch unanswered;
3. holds the start's continuations, `Peer::Resume`, as any held output,
   and feeds each back once released;
4. applies the journal's numbering, `Numbered`, once the decision that
   carried it is accepted and before it accepts another;
5. keeps the start's place from `Start` and its refusal from `Refused`,
   for its admission, its reports and its stop: what waits for the start
   it holds or answers not ready, as before the opening (section 3);
6. routes each connector's restore and catch-up asks, and what it says
   up, by the connector's number, as any of the connectors' port
   (section 5); a connector loads its own records through the root's
   store like any of its loads (connectors.md, section 14).

So the order is the engine's: the root never picks a phase, nor knows
what a load of the start is for.

A restart that fails stops the root's journal, which drops the
decision, its writes and all, and the root takes no decision after it:
since no decision can be refused, the root itself stops taking them.

## 9. Effects and verdicts, from the root

- **From an agent's call:** decoded as it arrives (engine/decoding.md,
  3), its envelope goes to the engine and its typed request waits in the
  root under its token; the fleet fences it, the engine asks its
  connector to take it up, and the root hands over the request it kept;
  the connector describes the effect and the engine checks it, asking
  for verdicts, which the root routes to each judge it names and back;
  the engine's answer (allow, propose, wait, refuse) goes to the
  connector, which keeps the effect under its key or the proposal's
  number, or drops it. All within one step, one decision.
- **From a procedure's step:** the step's decision comes up from the
  connector with its effects described; the root routes their checks as
  above, and the core's answers back to the connector, before the step's
  decision is complete.
- **Across connectors:** the judge of a requirement may be any connector;
  the root routes by the number the core names, never deciding which.
- **Made after the commit:** the request to make an outbox entry is a
  held output addressed to its connector, `Peer::Connector(connector,
  Released::Make { entry })`, released once its commit is durable and
  fed back to the connector by `iterate`, as is an act's answer under its
  key (engine/vocabulary.md, 2.5).

## 10. Worst cases and limits

- **Each child declares its limits:** its entrances' counts and sizes,
  and the formulas that size its edges (a record, a frame, a message).
  No child declares an output maximum or the most an event makes it
  write, since no route reserves room.
- **The root's watermark,** one number in entries, a field of the root's
  `Limits`, defaulting to the journal's commits in flight plus the
  door's outputs (`JournalSizes.commits` and `JournalSizes.door`):
  `default_watermark` adds `commits` and `door`. The commits alone bind after
  one decision that holds several outputs, since held outputs count in
  the backlog. It limits pacing, not memory
  (programming-model.md, 7.1); where a person's reads wait behind it, it
  rises.
- **The public watermark,** a second field of the root's `Limits`,
  half the watermark: public reads are admitted under it (section 3),
  so they never fill the backlog signed-in work is admitted to. It
  follows from the watermark and is not configured apart; the public
  reads in flight are the clients' component's figure, which the root
  keeps no copy of (`../protocol/limits.md`). A root that answers every
  public read busy, as `ops`'s does, has none.
- **No sum along routes,** and no worst case of the root's: the
  per-process estimate goes with the startup fit check
  (programming-model.md, 6.3).
- **The core's routes,** one number in its `Limits`: the most hand-offs
  one core decision routes, sibling continuations included. It is the
  bound of every drain within a step (each drain a `for` over at most
  `routes`, its predicate asserted empty after: section 5 and
  engine/vocabulary.md, 1.4), a loop's bound, not a reservation: nothing is sized
  by it. The profiles set it (small 20,783, standard 151,655); an
  application whose root wraps jig's core takes it from jig's profile.
- **The application's limits** are configuration, given to each child as
  its own; the conformance world runs every story under tiny limits and a
  low watermark.

## 11. What a root never does

- decide anything of the core's or a connector's: what to commit, what
  waits, whether an effect may be made, which judge to ask, the order of
  a restart;
- send an output any way but through the journal;
- hold anything between steps but its children, the journal and what
  section 2 lists;
- read or rewrite a value it carries between children, beyond wrapping
  it;
- give one child another child's type;
- route by content beyond the variant;
- install a connector's kinds in a core child: they go in its
  declaration (connectors.md, 2).

## 12. The reference root

`ops`'s root (`../examples.md`) is the reference: written to be copied,
commented as such, in section 3's shape and the draft's one page
(`temper/docs/design/draft/jig-domain-api.md`, 11). Its crate has one
module per part of this document:

```
<application>-domain/src/
├── lib.rs          the tree, re-exports
├── boundary.rs     the root's vocabulary: in, the engine's Event whole, one variant per connector,
│                   the store's answers, the application's own entrances; out, by child
├── store.rs        Key, Record, Write, Range: the children's wrapped
├── domain.rs       Domain, step, fire, due, release: the one shape (section 3)
├── route.rs        one arm per mark of the engine's, one function per connector (section 5)
├── admission.rs    try_step and the watermark, one arm per child's class (section 3)
├── translate.rs    the small total functions: its configuration's parts, what one connector says
│                   for another (section 6)
├── assemble.rs     `assemble(root, peer)`: outputs put together from their owners' parts (section 7)
├── limits.rs       the children's limits, the watermark's default, the policy (section 10)
└── tests.rs
```

Each connector classes its own events and gives its own declaration
(connectors.md, 1 and 2), so the root keeps no connector's classes and
no table of its kinds; the engine's peers go to its protocol layer
unread, which encodes what leaves for a host, so the root keeps no
link of its own. A new application copies it, replaces `ops`'s
connectors with its own, and lets the compiler list the arms to fill:
one in its events, one in the asks, one in release, one variant in its
store's `Key`, `Record` and `Write` and in its output, per connector.

Its hosts, the engine's own slots among them, are the engine's hosts'
port's (section 5), so the reference root holds no host's table and no
hub.

## 13. The world

The root has no world of its own beyond its application's: the
application's worlds run its whole domain on jig's conformance world
(testing.md, section 5), whose referee checks, from outside, that the
root kept every promise the conformance world checks: nothing a party,
a host or a system saw depended on a commit that was lost; every effect
made as its recovery class allows across a crash at every commit; no
effect made without its verdicts; a restart's steps in the core's order;
every effect a fake system observed matching, in that system's own
terms, the effect the core decided. Its own stories are the
application's.

## 14. Open questions

- **Generating the boilerplate.** A root's shape is the same in every
  application, but step code has no generic items outside lib
  (programming-model.md, 10.3), so roots are copied from the reference
  (section 12; `temper/docs/design/draft/jig-domain-api.md`, 14.5).
  Whether a role for shared generic mechanism ever carries it is
  skein's (`skein/docs/design/draft/component-kit.md`, 6.2). Default:
  copied.
