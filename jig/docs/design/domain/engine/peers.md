# The engine's other peers

2026-11-30. What the engine hears from and says to its parties, its accounts' component, its application and itself, and what a root puts together for its hosts, beside the store's, the connectors' and the hosts' ports (`vocabulary.md`, 2.4 to 2.7). It carries `temper/docs/design/draft/jig-domain-api.md`, 5.3 to 5.6. With these, every input a root gives and every output it routes crosses a port, so the pass-through goes (section 7).

## 1. The parties' port

- **What a party says** arrives as `Event::Party(..)`, decoded by the clients' component from a client's request, as the core's events were: a sign-in for an identity the application verified, with its expiry on the wall where the application caps it; who holds a sign-in; a sign-in's renewal (`../people/renewal.md`, 2); a sign-out; a party's act with its key and what it carries (`../operations.md`, 1); a read (`../operations.md`, 4); a watch of a subject or of a run's text; an unwatch; a delivery or a stream's piece taken; and a public read (`../people/public-reading.md`, 10).
- **What the engine says to a party** leaves as `Peer::Party(..)`, held or now as the core marks it (`decisions.md`, 1.2): a party's reply, a read's answer, a watched subject's document, a watch ended or refused, a sign-in refused, a run's text (now), an ended task's result for its person requester, a need arrived, a carried value unused, a source signed out, a public read's answer, and an application's subject delivered, its watch ended and an application request's outcome, which the root puts together with the part its connector keeps (`../root.md`, 7).
- **An application's own requests, subjects and reads** cross as a party's acts, reads and watches naming their connector (`../operations.md`, 1; `../connectors-facts.md`, 1.5). A root that prepares an application's subject or value before the core sees it, as `ops`'s and the test root's do, gives the party's act, read or watch once it has, as it gives the core's event today.
- **An application's pages read through this port** (`temper/docs/design/draft/jig-domain-api.md`, 5.3 and 7.2): what it shows a party of jig's state it reads for that party, by a `Read` (`../operations.md`, 4) whose reader is the application acting for the party its ask names, answered under that party's visibility and returned to the application, held as the party's own answer is; it joins the answer with its own records; a part it makes for one of jig's documents it makes from the facts the parts' ask carries (5.2). No page is made from jig's state otherwise.
- **Admission** (`vocabulary.md`, 2.1): a sign-in, a check of who holds it (`party::In::Whose`), its renewal (`party::In::Renew`), a sign-out, an act, a read and a subject or run watch are new work. A public read is public, admitted under the public watermark (`../root.md`, 3). An unwatch or a notice that a delivery or stream piece was taken finishes admitted work.

## 2. The accounts' port

The accounts' component's events and each generation of an application's credential granted arrive as `Event::Account(..)` (`../accounts-sources.md`, 2; `README.md`, 6.1), and the accounts' requests to the component leave as `Peer::Account(..)`, now: a component's request, a signing, a closing. Both are the accounts child's own values, as the core's events carried them; a usage read, a list or a grant the engine routes to its hosts, as today. Admission keeps today's classes.

## 3. The application's port

- **What the application says** arrives as `Event::Application(..)`: a project's period, checked against the core's policy; stopping and settling (`restart.md`, 5); a project's charters installed (`project-charters.md`); a recipe's move; the deployment's acts the application makes itself, an act, a person's task in no project and a recurring procedure (`../operations.md`, 1; `../people/acts.md`, 3); and the application's own reads of its notes, an index and a recall.
- **What the engine says to the application** leaves as `Peer::Application(..)`, beside the start's (`vocabulary.md`, 2.6): a project made, drained and restarting with its wait, held; a brief failed for its log, a restore refused, a recipe moved, a charter set refused, the notes' answers and a request it made for a connector refused, now; the answer to a deployment's act the application made, held; and the settings its service applies itself, workers' admission, providers' configuration and the models' catalogue, now, each at its place among the decision's outputs.
- **A deployment's act answers where it came from:** one the application made, by `Peer::Application`; one a connector said up, to that connector under its key (`vocabulary.md`, 2.5).
- **Admission keeps today's classes:** a period and an act are new work; stopping and settling are always taken (`restart.md`, 5).

## 4. What a root puts together for a host

- **The hosts' port's other half** (`vocabulary.md`, 2.7): what the engine asks its root to put together for a host leaves as `Peer::Hosting(..)`, held or now as the core marks it: a claimed run to put together with its connectors' parts (`preparation.md`, 5), held; a call's answer to render, held where its part is recorded and now where it is not (a run's read, an effect's wait, a settled call refused, a note busy, `decoding.md`, 7); and an assignment dropped for a run its host never started, now. The root gives back what it put together or rendered as `Event::Hosting`, as today.
- **What a root makes for a run from its own state** crosses as `Event::Hosting` too: a run's act or read for a call its application translates with its root's state (`../operations.md`, 1); a named call's answer its application decided (`decoding.md`, 3); and an offered topic subscribed for a call, its read resources named. Each finishes or makes work as its event does today.
- **A run's guides,** decoded at the edge, arrive by the run's link as `Event::Host`, and the engine fences them by the run's attempt, as the root's check of the attempt fences them today.
- **An effect's answer deadline** is the engine's own timer (`vocabulary.md`, 2.1), fired by `fire` on the wall clock as finishing work; no root arms one.

## 5. What a connector says of jig's work

- **By the connectors' port, by its number** (`vocabulary.md`, 2.5): what a root says today for a connector it translates in the root reaches the engine as `Event::Connector(..)`, at the same place among the root's inputs: subjects marked changed, an effect started, a projection settled, a procedure's waits, a procedure woken, and a topic's news, each by the `Up` its capability has.
- **A connector's own operations on jig's tasks,** which temper's forge and `ops`'s observability make in their roots from the roots' state, are cases of the capability their subject belongs to: a task held, with the source the connector names or none; a failed task's holding kept for its root; a writer slot taken for an outbox entry and freed; a task's interest in a topic subscribed and removed; a task's tree cancelled, failed, released or rehomed in the deployment's name; a repair or a follow made, and its refusal; an application request's core part; an adoption's answer and its collaborators. None names a child's event: each is the connector's in the contract's values.
- **Same effect by construction:** each reaches the handling the root's event reaches today, with its admission class, its checks, its reply and its order, so moving it changes no behaviour. What only a root's own state can judge, the root judges before it speaks, as today, and a root that steps the engine inline to read back what it did still does. A value one of these carries that only a core child named moves down into the contract, the child re-exporting it, as the operations' values did (`../operations.md`, 6).

### 5.1 What the engine gives a connector

A connector its root translates needs some of the engine's values within a decision: a number
for a record it makes, a candidate number for an outbox entry, a task's seed, an effect's owner,
a subscription's number, a call's reservation, its adopted parties' numbers. The engine gives
each by the connectors' port (`vocabulary.md`, 2.5). No root takes one of the core for it (`vocabulary.md`, 2.3).

- **Said without the number, numbered by the engine.** What a connector says up only to have
  it numbered goes up without the number, and the engine numbers it as it takes it: a
  subscription's news (`topics::Up::News`), an amendment's message among a procedure's
  operations, a notice.
- **Asked and given within the step.** What a connector needs before it can go on (a seed it
  names branches by, with the delegation of the live task it would delegate under where it
  names one, an owner it stages an effect under, a subscription it queues, a candidate
  entry a gather keeps across decisions, a call it reserves, parties it adopts) it asks for up,
  naming the request by a token of its own, in the capability the value is for. The engine
  takes it as the core takes it today (the same checks, numbers and refusals) and answers in
  the same step, by an ask of that capability naming the request: a notification carrying the
  value or the refusal. The root hands it to the connector as it hands every ask (`vocabulary.md`, 2.5), and the
  connector goes on from there, in the same decision. A value given and never used leaves a
  gap, as today's unused numbers do; what the connector keeps of it it says up, as it says a
  kept candidate today.
- **Whose token.** A token that never reaches the engine (a request decided within one forge
  step) is the root's own, from the root's own count, as a staged call's is (`vocabulary.md`, 2.7).
- **What it replaces.** The core's `fresh`, its counters' candidate reservations, its
  `*_seed` functions, `effect_owner`, `connector_news`, `reserve_connector_call`,
  `decide_named_call`, `connector_adopt_parties` and `bind_seeded_goal` are the engine's own,
  called by the core's routes alone. A root asks none of them, and jig's roots read nothing of
  the core: what they read to admit a connector's read, to judge a charter's room or to drop
  a stale attempt, the engine judges itself, from its configuration and its own records. A
  charter's room is `Config`'s, in plain sizing terms the application's charter protocol makes
  from its codec's bounds, so the core judges it with no dependency on that codec, where a
  party's act or the start's load would change the charter, refusing as the root did.
- **Why an exchange.** A connector's code that needs the value goes on in the route of the ask
  that gives it. That keeps each value the engine's, checked where the core checks it, and adds
  no function to the engine (`temper/docs/design/draft/jig-domain-api.md`, 4.5). A range of
  numbers granted ahead would be a second mechanism, and a seed can't be granted ahead of the
  checks that make it.

### 5.2 What the engine tells a connector

A connector, and a root that translates one, reads nothing of jig's state: the engine has no
read function (`temper/docs/design/draft/jig-domain-api.md`, 4.1 and 4.5). What it decides with
comes in the port's values, and it keeps what it needs of them in its own records, keyed by
jig's task numbers (the draft's 6.7).

- **An ask carries what its handling reads,** as the decision that asks finds it: of the task it
  names, that task's context; of a call, its caller's delegation (project, authority, numbers,
  tasks left) and its record's state; of a part of a document, a read or a task line, the
  rows' and the party's facts the part shows; of a settings judgement, the revision's values
  it judges against. So does what the engine asks a root to put together or render (section 4).
  A fact a handler needs is added to the value that reaches it, never fetched.
  The in-process related-task facts in a row's parts ask (`RelatedTask`)
  carry the task's number and bounded title, its one title
  (`../tasks/README.md`, 3, *Its title*), and no name beside it. They also say whether the task is
  waiting and whether it is an application delegate. A gathering's
  own live delegates can thus be selected and counted by state before the
  separate bound on the delegate lines it draws. A live descendant's
  hold also says whether its escalation awaits a live task in the project
  (by task number), awaits a decision elsewhere (without an identity),
  or was rejected. It carries no rejection words. The row and its live
  descendants can name their nearest live goal in the project, with that
  goal's hold and the identity of its live closer, if any. This uses the
  live records, including ancestors above the selected row, not the cut
  of displayed lines. An ended or absent goal cannot supply these facts.
  A changed holder or decision refreshes the ancestor's parts as a changed
  task does; changes to the goal or closer facts also refresh watched work
  that depends on them for a current hold.
- **A work root's origin words** (`TaskFacts.work_origin_title`) are for
  the accepting party alone. In a live work-roots parts answer, they
  are the source conversation's title as it stands
  (`../tasks/README.md`, 3, *Its title*), if jig can establish it from a
  live or retained record of that conversation in the same project for
  that party; otherwise the copy kept at the work's start, the
  conversation's first line then, stands. A watch of those parts is made
  again when the conversation's title changes. Jig makes this join in
  the bounded parts read; a connector does not read the source itself.
- **A task's context is its facts.** The contract's `RunContext`, a task as an activation
  finds it, is the one value any ask carries for a task: beside a run's facts, the task's
  lineage (its root, its depth, its nearest tracked goal with that goal's words and ending), its
  phase and hold with their revisions and walls, why it is due, its offered inbox's position,
  its questions, and its delegates' executors, contracts and phases. A
  connector's procedure context can name the task's work root and the
  other work roots on that root's live, same-project requester chain,
  nearest first. These name tasks by number, bounded title (its one
  title, `../tasks/README.md`, 3, *Its title*) and flags;
  work identity is independent of requester root. This is projection
  evidence, not a basis for delegation or authority.
- **A connector's own work is told to it as it changes** (the draft's 6.3): its procedure
  tasks' lifecycle, each with the task's context, their delegates' moves from phase to phase,
  each with the procedure task's context again, and each step's outcome
  (`../connectors-procedures.md`, 1.8); the holds taken and released on its resources, by
  task, each with its holder's selected recipe, that recipe's parameters and revision and its
  standing, its context again whenever what its connectors decide from moves (its recipes,
  its phase, its placement and its closer), and a claim declared and not yet taken, as a hold from its
  claim (`../connectors.md`, 3.3); and at its restoration, each hold taken and each claim
  waiting on its resources, told as when it was made, the context of each of its live
  procedure tasks, and the liveness and context of each task its restored rows name, which it
  names in its restore answer. So what it keeps of its own tasks is current, and the engine fences a
  decision made from a stale copy by what it names, as it fences one today: a step no longer
  offered, a hold's or a spec's revision moved, a task gone, each refused with why.
- **The people a document counts.** A document's ask carries, beside its rosters, the display
  identity (login and name) of each person its connector names as counted in one of those
  rosters' projects, a member or one no longer: the connector names them, by project, as they
  change and after its restoration, and the engine makes that project's documents again when
  they or one's identity changes. So a forge's approval panel names a counted signer who has
  left the project as it did, and no other party is read (the requester's ruling, 2026-11-30).
- **What jig judges, the engine judges.** No root or connector checks ahead what is jig's to
  decide (authority over a tool, a note, a connector's read or write; a run's proof, a call's
  replay and room; an LLM choice; delegation room and spend; a writer slot): it acts or asks,
  and the answer or refusal, with authority's findings (`../operations.md`, 5), carries what its
  words need.
- **Of the tasks it neither runs nor holds a resource for,** a connector knows what its own
  tasks' contexts name (their delegates, dependencies and lineage) and what a projection's feed
  carries (`../connectors.md`, 8), and follows no other: it has no interest in a task and
  keeps no copy of jig's state. What an application did by following others is jig's own rule
  or a read, with the same outcome for a person (the requester's ruling, 2026-11-30):
  - a run that tells of its project's tasks reads them itself, as its task's requester
    (`Standing::Requester`, `../operations.md`, 4), rather than being given them in its words;
  - a standing task whose person leaves its project jig moves to the project's owner, in the
    decision that saves the roles (`../tasks/standing.md`, 3);
  - a holding may carry an idle bound, which jig keeps and holds its task at
    (`../tasks/holds.md`, 5);
  - a charter's live holder in a project, for each label (the lowest-numbered live agent task
    of that charter, standing or not), jig resolves and tells each effects connector as it
    changes and at the connector's restoration (the requester's rulings, 2026-11-30);
  - a row an application keeps of a task made for a person it reads, or watches, through
    this port as that person (section 1).
- **Why no read.** A read would be a second edge beside the ports, every caller of it deciding
  with jig's state outside jig's decisions; facts carried by the ask are taken in the decision
  that asks, so what a connector decides from them is what jig decided with.

## 6. The engine's own continuations

- **One opaque continuation,** `Peer::Resume(Resume)`, held, which the root feeds back as `Event::Resume` once the journal releases it, always taken (`vocabulary.md`, 2.6). It carries what the core asks back after a commit: the start's continuations, a host's (`vocabulary.md`, 2.7), and a public read's wait, which the engine rechecks against the commits since (`../people/public-reading.md`, 10). No root reads one, steps the fleet with one, or keeps a callback of its own.
- **Tokens are the engine's,** each a flight's id (`continuations.md`, 4), so a root routes one peer and reads nothing, and the engine finds each by one lookup whatever it carries. A token the engine no longer holds is dropped, and a cold start drops what the journal held.

## 7. No vocabulary but the ports'

- **No pass-through:** every input a root gives and every output it routes is a port's, and a root has no arm for a vocabulary of the core's own (`vocabulary.md`, 2.2).
- **The core makes the ports' values itself** (`vocabulary.md`, 2.3): its routes append the engine's `Request` by mark and peer, and what it makes for itself stays inside `jig-domain-core`. No root, protocol layer, kit or world steps the core with an event of its own, reads a request of its own or calls one of its entrances.
- **Each port owns its values:** a record that crosses a port is that port's, and the core's vocabulary carries it whole where the core makes or takes it, so no concept has two types.
- **Nothing stored or sent changes.** The ports are in-process; every record, key, layout and wire stays as it is.

## 8. Why

- **By peer:** each root routes each peer one way, to the clients' component, the accounts' component, its service, its hosts' renderer or back to the engine, and reads none of the engine's cases to decide where one goes (`temper/docs/design/draft/jig-domain-api.md`, 4.2).
- **Today's records, moved:** each port's values are the records the core's events and requests carried, so every root, protocol layer and test moves by envelope, and nothing they mean changes.
- **The deployment's acts by their maker:** an act's port names who made it, and its actor decides how it is checked, as today (`../operations.md`, 1), so the same act from the application and from a connector is checked one way and answered to its maker.
- **A root's rendering as the hosts' port's:** a call's answer is rendered by the application's own renderer, which only the root holds, so the engine asks for it as it asks for a claimed run to be put together, and takes the bytes back as it does today (`decoding.md`, 7).
- **A connector's operations on the contract,** not the core's events: the contract is what a connector may rely on (`temper/docs/design/draft/jig-domain-api.md`, 6.7), and a root that steps a core child is how roots came to reach into the core.
- **The ports' values made where they are decided:** a vocabulary of the core's own beside the ports' would be a second type for each output, converted at the edge; the vocabulary crate holds only what crosses the edge, and the core what it makes for itself.

## 9. Later

- **Children's values at the edge:** a party's reply, the accounts' events and requests and a deployment act's outcome are the people and accounts children's own values, crossing whole by the vocabulary's modules for those children (`README.md`, 3) until a later pass moves them into the contract or the ports' own values.
