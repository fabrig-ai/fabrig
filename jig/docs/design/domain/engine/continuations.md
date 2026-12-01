# The core's continuations

What the core keeps while an answer it will resume is owed, and how that answer finds it: one record per request, a flight, named by one token, the flight's id. It covers the children's answers, the connectors' judgements, the engine's own `Resume` (`peers.md`, 6) and the core's own work within a decision (`vocabulary.md`, 1.3). A load is the store port's and keeps its own token (`vocabulary.md`, 2.4). This is `temper/docs/design/draft/jig-domain-api.md`, 10's "one typed lookup" and its 5.6's token, and pays `jig/docs/development/debt/D002-core-untyped-continuations.md`.

## 1. A flight

- **What it is.** A flight is the core's record of one answer it is owed and will resume. The core makes it with the request, and it holds, by kind, what the answer resumes: a party's request routed to the tasks child, a run's call, a creation collecting its holdings, a claim, a procedure step's holdings, a resumption after a commit, a watch. The answer that resumes it ends it. So does its owner, where the owner's work ends first: a start halted, a task ended, a person signed out. A watch is a flight for as long as its party watches, since the views child names it in every delivery.
- **One slab.** The core keeps every flight in one slab, so a new kind of continuation is a variant, never a table of its own.
- **Its id is the one reply token.** Every request whose answer the core resumes carries the flight's id: a child's `ReplyTo`, owner, request or watcher token; each connector judgement's token (`owner`, `watcher`, `reply` or `request`, `../connectors.md`, 2); and the engine's `Resume` (section 4). Nothing else names a continuation of the core's. No task number, run number, band of numbers or sequence of the core's own stands for one, and an answer whose token finds no flight is never tried against a second table.

## 2. Finding one

- **One lookup.** An answer finds its flight by its token, in one lookup of the slab.
- **Only the kinds it may resume.** An answer lands only a flight of a kind it can answer: a connector's claim answer lands a claim, a `Resume` lands one of section 4's kinds, a tasks child's `Done` lands one of the task routes. A token whose flight has ended, or whose flight is of another kind, finds nothing and leaves that flight where it is: the answer is stale. Its route says what a stale answer does; most do nothing, and a tasks child's refusal still refuses its caller where the request carried the caller's own reply right.
- **No search.** No route walks the slab to find one flight. Where an input names a flight by its sender's own token rather than by the flight's (a party's watcher, which its connection chose), the core keeps one index from that token to the flight's id, made and ended with the flight. A flight that waits on another request's answer is kept in that request's flight, or names it by its id. Routes walk the slab only to visit every flight of a kind in a state: the watches a change marks, the parked batches whose reports came or whose wait passed, the flights an ended task or a signed-out person leaves behind, and the inspection's walk (section 6).
- **Narrowed once.** A route that lands a flight matches its kind once. No `unreachable!`, `expect` or fallback re-matches a flight, or the payload taken from it, whose kind the route has already fixed. A flight that collects several answers (a creation's holdings, a claim's connectors) is updated in place by each answer and taken whole by the last.

## 3. A claim and a procedure step's holdings

- **A claim is a flight.** It lasts from the first `Claim` the engine asks of its workspaces' connectors to the tasks child's answer to the claim (`preparation.md`, 4). It holds the attempt, the run being claimed, the parts still owed and whether one was refused. Each connector's `Up::Claim` names it by `request`. The tasks child's claim carries its id as `reply_to`, and the child's `Done`, `Refused` or `WriterWaiting` lands it. No table keyed by task stands beside it. The restart's room (`claim_fits`) reads the claim from the flight its claim event names, and a reader that asks of a task whether its claim is pending answers from the task's own preparation, which it keeps anyway (its workspace, its proof).
- **A procedure step's holdings are a flight,** from the step's `ProcedureHoldings` asks to their last answer (`../connectors-procedures.md`, 1.3). Each answer names it by `request`. The step's batch then goes to the tasks child under a reply of its own.
- **Why the judgements carry a token.** Every other judgement a connector answers already names what the core resumes by a token (`DelegateHoldings` and `Holdings` by `request`, an effect's by `owner`, a document's by `watcher`). A claim's and a procedure step's answers named theirs by task, attempt and step, which the core could only find by a table keyed by task or by walking the slab. Their asks keep the task and the step, which the connector reads for its own work.
- **What stays keyed by task.** A run's preparation is the task's own state, one at a time (`preparation.md`): the connectors' plans, sections and the brief child's gathering name the task, and the core keeps the preparation by its task. That is state the task owns, not a reply token. The fleet answers an attempt by its run and its attempt, which the run's proof keeps (`executors.md`, 1), so an attempt's answer is the fleet's identity, not a continuation.

## 4. Resumptions after a commit

- **`Resume`'s token is a flight's id** (`peers.md`, 6). Three kinds of flight are resumed by one: what the hosts' module holds until a commit is durable (a relayed message, an acknowledgement, a turn or a part kept, a cancel, a settled call's answer; `vocabulary.md`, 2.7); a public read waiting for the commits before it (`../people/public-reading.md`, 10); and the start's commit continuations (`restart.md`, 4).
- **A `Resume` lands only these kinds,** and a child's or a connector's answer never lands one. A `Resume` whose flight has ended finds nothing: a start halted drops its continuation's flight, so its `Resume` is stale.
- **They keep what they kept.** Holding one doesn't make the core busy: it is the journal's to release, so it counts toward neither the core's quiescence nor the engine's idleness, as before. The hosts' module still charges a held output's bytes when it is held and frees them when it is taken.
- **In memory only.** No `Resume` is stored or sent, and a cold start drops what the journal held, so a token's value changes nothing outside the process.

## 5. The core's own work

- **One entrance per decision.** What the engine's `step` and `fire`, and the tests' access, give the core's routing is the decision's entrance: one per decision, dispatched first.
- **Its own work is its own type.** What the core's routes queue for later in the same decision is its own work: a child's event for its route, a continuation one of its routes made. No item of its work carries an entrance, and no entrance is queued as work. A route that hands a child an event queues that child's event, never an entrance wrapping it. What the stopping gate refuses or lets through, of an entrance and of the work queued in its decision, stays as it is (`restart.md`, 5).
- **Why apart.** An entrance carried as work let the core's dispatcher be reached by a port's input from inside a decision, so its arms had to be written for both, and each arm that only a port could reach became an `unreachable!`.

## 6. Inspected

Each live flight is a row of the inspection's flights table (`../testing-fakes.md`, 1.1): keyed by its kind and its task where a task owns it, and by its kind and its token where none does. A resumption after a commit is owned by no task, since a task's ending doesn't end it.

## 7. Why

- **One namespace.** A reply token tried against a second table, or dispatched by its number's range, can resume the wrong work, and every table that holds a continuation needs its own fallback and its own impossible arms (`jig/docs/development/debt/D017-unreachable-re-narrowing.md`). The slab's ids carry their generation, so a stale token misses rather than reaching a newer flight in the same slot.
- **A token on the judgement, not an index by task.** An index from a task to its claim would be a second name for the flight, kept in step by hand. The token is what the other judgements already carry.
- **Loads apart.** A load's token is the store port's: paced in its two lanes by `Limits::load_slots`, retired and reclaimed with its pages, and unique among loads (`decisions.md`, 1.3). Folding it into the slab would mix the store's pacing into every flight.
- **Watches in the slab.** A watch is answered by the views child under its id for as long as it lives, as any flight's answer is, so it stays a flight rather than a table of its own.

## 8. Later

- **Counted by walking.** A kind's count, which admission's bounds read, walks the slab; a count kept per kind would answer them without the walk.
- **Tokens of no flight.** The fleet's start and adoption still carry a reply right made from the task's or the run's number, which the core discards, since the fleet answers by run and attempt; and two synchronous requests (a turn's admission, a pool's first period) carry a reply right of zero that their own route takes back before any other. Whether these carry no reply right at all.
- **People's tokens:** whether a people request's token and a flight's id each take a type of their own (`../people/README.md`, 11).
