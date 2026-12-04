# Testing the domain

Provisional, 2026-10-07, revised 2026-10-30. How jig's domain is tested,
and how it tests an application's: the worlds of jig's own parts, the
core's world, and the conformance world every application runs its
domain on, with the referee that holds it to jig's promises. It applies
testing-strategy.md to jig's domain layer; the tiers below the domain
(protocol, simulated, the real loop) are `../protocol/service-testing.md`'s,
section 1. What is still open is listed in `testing.md`, section 10.

## 1. In one page

- **Domain worlds first,** as testing-strategy.md, 2.2 has them: every
  child domain of the core has its world, the core has its own, and so
  does the hub, none of them needing a protocol layer.
- **The conformance world is jig's gift to applications.** It runs an
  application's whole engine domain, its root over jig's core and its
  connectors, against jig's fakes for the store, the hosts and the
  parties and the application's fakes for its systems; it crashes the
  engine at every commit, holds and fails commits, loses hosts; and
  jig's referee checks, from outside, every promise of model.md,
  section 11.
- **Generic in the world, concrete in the domain.** Worlds are ordinary
  Rust (programming-model.md, 10.2), so the conformance world is generic
  over the application, through a trait of the test kit's. No step code
  is.
- **A test connector** stands in for an application in jig's own worlds:
  resources, holds and pools, priced effects, requirements, procedures,
  topics and faults, all drawn from a seed.
- **Faults everywhere, limits tiny,** replayed from a seed, on skein's
  world harness, within the suites' time budgets.

## 2. jig's tiers

| Tier | Real | Faked |
|---|---|---|
| step tests | one step function; authority's checks | its events, by hand |
| a child's world | one child domain of the core, or the hub | its parent, scripted; its neighbours |
| the core's world | the core with every child, under a root of jig's own | the test connector, scripted hosts, scripted parties, the store |
| the conformance world | an application's engine domain, root and all | jig's fakes, the application's fakes, the faults |
| an application's system worlds | its engine, its workers and its agents' domains together | its systems' fakes, at their domain faces |

Every world runs on skein's world harness: one loop, one seed, the
referee in the loop, the heap counted at every iteration
(testing-strategy.md, sections 6 and 7).

## 3. The children's worlds

- **tasks:** batches, lifecycle, holds and queues, inboxes, wakes,
  proposals; a task's label, flags and last activity, cancels with a
  grace across a restart, goals per project, the ended indexes saved as
  tasks end, what parties and agents ask alike, and each task's
  revision, its moves and its charter version's models (tasks/README.md,
  section 7).
- **authority:** step tests only, as a decision over data; one batch
  under a task and under a party answering alike, and `AsAllowed`
  resolved over generated pools, roles and caps (authority.md,
  section 11).
- **people:** sign-ins and credentials minted, roles, requests,
  inboxes; operations alone and in compound requests, made whole or not
  at all; read positions over conversations, live and ended, across a
  restart (people/README.md, section 10). Its request step tests and its world
  fill completed-answer capacity: a `Seen` progresses without saving an
  `Answer` on success or any routed refusal, while a new ordinary key is
  busy. Ordinary reservations exclude `Seen` flights exactly, and the
  pending, flight and waiter bounds apply. Duplicate waiters each get one
  terminal; pending conflicts, retained replay and conflicts, and
  reprocessing to a maximum watermark are checked in the step and world
  tiers (people/acts.md, 1, and people/README.md, 5).
- **fleet:** hosts of both kinds, placement, fencing, graces, adoption;
  host needs per charter version, a run of an older version placed on a
  host its version allows and the newest's does not (engine/settings.md, 3).
- **brief:** sections planned, gathered, cut by size, a required one
  missing; connectors' sections as sizes and tokens only.
- **views:** watches of jig's subjects marked by generated commits: a
  task query by the tasks it matches before a decision or after it, `me`
  and an inbox by their party's changes; changes coalesced, one delivery
  in flight per watch, and the watches' limits refused at the entrance
  (engine/views.md).
- **notes:** its own concern.
- **accounts:** its world checks source deadline creation,
  merge and restore with injected monotonic/wall clock pairs: later,
  earlier and equal resets, the old pair kept on a tie, a no-reset
  limit overriding a timed one to `None`, and indefinite limits kept
  until resumed. Restore preserves the exact saved wall; timers are
  checked just before and at the monotonic deadline (accounts-sources.md, 2).
- **the hub,** with agent capabilities of both kinds, smith's: agent
  processes, `smith-host-domain` over smith's agent processes over skein's
  fake LLM;
  and, as the in-process kind, `smith-inline-agent`'s runs over skein's
  fake LLM; with turns that open windows, and messages refused and left
  unread: hosts/README.md, section 9.

Each child's world plays its parent and the store as engine/decisions.md, 1.6
says: it keeps saved records, commits at the end of each step, and
restarts by restoring them, so restart is tested in each child before the
core exists.

## 4. The core's world

The core with every child beneath it, under a root of jig's own for
testing, against fakes that share none of its types:

- **jig's test connector** (`testing-fakes.md`, section 1);
- **one to three scripted workers and the engine's own slots,** whose
  runs play scripts: turns, calls, waits, parks, answers, crashes and
  silence;
- **scripted parties,** making requests and answering what waits for
  them;
- **the store,** skein-kv's in-memory mode, slow, holding commits, or
  failing one, which stops the engine;
- **restarts,** cold, at drawn moments or at one a scenario chooses, from
  the store's last durable commit.

For model effort edits the referee compares an admitted **name**, never
just a valid position. Across edits, advances, preparation and cold
restart it checks which tasks actually moved and what their runs can
take. The expected selection comes from creation or a documented
migration, not from resolving the saved position in the edited list
(`engine/settings.md`, 4; `tasks/README.md`, 3).

Its root holds the engine as every root does (`root.md`, 3), and what
drives that root drives the engine as a root does: the core world's
kit, the reference service and the conformance harness step and fire
it, through the root or past it where a story races the root, and ask
its timers by the engine's functions, under the admission the driver
keeps (`engine/vocabulary.md`, 2.1). They give the engine only its
ports' inputs, the start's from the store's open; what they read of the
core's state they read through the tests' access below, since the
engine has no read of its own (`engine/vocabulary.md`, 2.3). Outside
`jig-domain-core`'s own tests, none calls the core's entrances.

**The tests' access.** The module `jig_domain_core::test_access`
gives kits and worlds the core exclusively. `core_mut(engine: &mut
Engine) -> &mut Core` sets up a child's state that no port can give.
`step_core(engine, env, event, out)`, the core's own step of one of its
events with its outputs appended to `out` as the engine's `Request`,
drives what only the core's own step routes (the fleet's host commands,
a list's or a usage's read). The core's own `Event` is public through
the module alone. Beside the module, the engine's `drain_facts(engine:
&mut Engine, limits: &Limits)` discards the children's queued
observations as `Core::drain_facts` does, deciding nothing, for a test
world that steps its root without routing them; it gives no access to
the core, and a root's own `drain_facts` (temper's `Domain`'s) calls it
in place of the module. The module is compiled in every build, public and
hidden from the crate's documentation (`#[doc(hidden)]`): no cargo
feature gates it, since a feature that test builds turn on and others
don't builds `jig-domain-core` and every crate above it twice, and no
workspace crate has features (`skein/docs/foundation/cli.md`, 3).

The gate is the repository step's rule (`tools/repository-step/design.md`,
3): no production source names `test_access`. A source may name it only
in `jig-domain-core`'s `lib.rs` and `test_access.rs`, in a test kit or
world (a package under a tree's `testing/` or `tests/`), or in a test
file (under a `tests/` directory, `src/tests/` among them, or named
`tests.rs`). So a root's non-test source never reaches the module.
`jig-boundary` also refuses a production manifest anywhere in the
workspace that lists a core child's crate among its normal dependencies,
except the core's, its vocabulary's, the contract's and the children's own
(`engine/README.md`, 3); development dependencies, test kits and worlds
are outside this rule. Setting these up by the ports and seeded stored
records instead is a later pass (`engine/vocabulary.md`, 3; `engine/vocabulary.status.md`).

Its stories are engine/world.md, section 1's; its referee is `testing.md`, section 6's.
Beside the referee, the documents the core delivers are held to a
reference made from outside: a task query's rows against every task the
scenario made, filtered and ordered as the query asks, its ended part
within what its index serves; what each task waits on against the
tree and the entries the scenario made.

The `joint_clock` and documents fixtures compare a source's
deadline in task waits, accounts and deployment documents and in its
stored reset. Different injected clock pairs between reads leave those
wall facts exactly equal, including after restore: literal equality,
never a real-clock sample or tolerance (accounts-sources.md, 2; engine/decisions.md, 1.4).

The charters and templates stories check `me`'s
`resolved_default` with catalogue and charter orders opposed, explicit
and omitted intent, a chosen executor, no eligible model, and account,
policy, membership and effective-executor changes that refresh the
preview, and each project's offer: a provider with no usable account gives
no model, and an account's change changes it. The rule is a run's check's
(accounts-uses.md, 1.3), and the payer the current receiving party (engine/views.md, 1).

Settings (engine/settings.md) are tested where each part lives, most
of it below this world: the current settings from defaults and changes,
the check, a charter's version for a revision, the held revisions'
accounting and the bounds' arithmetic as step tests of the core's
settings functions, pure and fast; the records' round trips over
fixed-rule values in the store's tests (`../protocol/store/testing.md`, section 1); the
document's members read as defaults, and the settings' limits, in the
configuration's tests; the change's and the move's records in the
client wire's. This world holds what needs the decision and the
children together: the stories of engine/world.md, section 1. None needs a
process: the world's cold restart shows what a restart keeps.

First-start and restart stories use people roster capacities equal to
and above the actual configured project count; they seed the whole set
and keep it across restart. Invalid programmatic configuration is
`Core::new`'s precondition, never an invalid world constructor or a
catch-panic scenario (engine/README.md, section 8).

The inbox and ended-mark fixtures control the current subject,
role and requester and the interleaving of ended-record and position
loads with overlapping marks and forget. A completed `Seen` retried
after mark and forget answers `Unknown`, writes nothing and never
recreates history; lost authority can answer `Role`. Holding the journal
commit proves no external success leaves early. Crashing and restoring
recovers only committed read positions or committed absence, with the
mark and any consequent forget atomic (people/README.md, section 5). These
proofs are in the step and world tiers, within their budgets.

**A crash sweep holds its prefix once,** as section 5's
`Cut::EachCommitFrom` does. A sweep over a story's cuts (both sides of
its commits, a commit's or a restart's file operations, a second kill
during a recovery) runs the story once: at each cut it sweeps, the world
forks (`skein_fork::split`, `skein/docs/design/testing/layout.md`, 1),
and the child takes that cut as a world built for that cut alone would,
through the same crash, cold restart, recovery and checks, its closing
oracle included; the parent waits for it and goes on uncut to the next
cut. A child that fails fails the sweep, naming its cut, and the sweep
checks the cuts its children passed against the cuts its reference run
counted, so that it misses none. Cases that share a setup and differ
after it (a family's routes, a story at each of its boundaries) fork
after the shared setup the same way, each child running its case and
its checks to the end. A sweep whose fixture is drawn from each cut's
own seed keeps building its world per cut, since one world would change
what it covers.

## 5. The conformance world

What every application runs, and what makes jig's promises its own.

- **What jig gives:**
  - the harness, generic over the application: it builds the
    application's root from its configuration, feeds it events, takes
    what its journal releases, and plays jig's peers itself (5.1);
  - the fakes for jig's peers (`testing-fakes.md`, section 1);
  - the faults: a crash after any commit, the engine restarted cold from
    the last durable one; commits held, so the engine runs ahead; a
    commit failed; hosts lost, slow, or back after their grace; parties
    sending a request twice;
  - the adversarial scenarios every application runs, with tiny limits:
    - an effect's copy arriving late, after its retry deadline and after
      a retry; a target state another hand reached too;
    - the engine restarting again and again while an effect is
      uncertain, before its deadline passes;
    - a judge's facts changing between its verdict and the effect;
    - a pool shrinking while its slots are held and a task waits;
    - the policy narrowing while a proposal waits, an entry is committed
      and a run is live;
    - a standing task running across many periods;
    - many sessions and sub-agents of one run near the end of its
      budget;
    - a compound request, the engine crashing before and after its
      commit and the request sent again: made whole once, or not at all,
      and answered once;
    - a cancel with a grace across restarts: the task finishing within
      it, or cancelled once when it ends, from the grace kept with it;
    - a party's and a run's decisions about one task racing: the one
      named with a revision that has moved refused, never made over the
      other;
    - a conversation ending while its party reads it, the engine
      restarting between: no turn read comes back unread, and a task
      forgotten once read leaves nothing a page shows;
    - a task query watched while its tasks end, and watched again after
      each restart: every delivery after its commit, the ended ones
      found through their indexes;

    Each runs with the application's own kinds. One the application has
    no kind for (a pool, where its connectors take no pooled holds) is
    reported as not applicable, never faked with a different mechanism;
    jig's own worlds still cover it;
  - the referee (section 6).

- **What the application gives** (5.2):
  - its root, built from configuration, with two functions between its
    own vocabulary and jig's ports;
  - its store, holding its rows as its protocol layer encodes them;
  - its systems' fakes, as step machines, each reporting what it saw in
    the referee's terms: which effects reached it, under which keys, on
    which resources, of which kinds, at what condition. The fake reports
    what it observed in its own system's terms, mapped by the fake, never
    by the root, so a root that mistranslates an effect is caught when
    the observed effect differs from the one the core decided; and its
    protocol's stand, which decodes and renders what jig's peers carry in
    the application's own encodings;
  - its scenarios: the parties' scripts, its systems' starting state and
    faults, its agents' scripts;
  - the policy each scenario runs under, which the referee reads as its
    independent statement of what is allowed, and whose kinds hold each
    kind of effect's recovery class, which the referee holds the fake
    system's observations to.
- **Crashing at every commit.** For a scenario, the focused suite crashes
  after a few chosen commits and checks the story still ends as it
  should; the fuzzy suite sweeps every commit of the scenario, and draws
  cuts at random across random worlds. A sweep using `Cut::EachCommitFrom`
  holds its prefix once: the run forks at each commit from the one
  named, and the child takes that commit's crash as `Cut::AfterCommit`
  does, through the same cold restart, and ends the story; the parent
  waits for it and goes on uncut, so no cut repeats the commits before
  it. A child that fails fails the run, naming its cut, and the run's
  `Outcome` lists the cuts whose children passed, so that a sweep checks
  it missed none.
- **What it catches,** where its scenarios reach: a root that sends a
  held output early, splits a decision across commits, admits after a
  child changed, restarts out of the core's order, lets an effect reach
  a connector unchecked, or translates one wrongly (root.md,
  section 11); and a connector that repeats an effect beyond its
  recovery class, gives a verdict on facts older than their freshness,
  forgets a retry deadline across a restart, or decides differently when
  stepped twice on the same facts.

### 5.1 jig's peers, played by the kit

Every one of jig's peers is a port of the engine (`engine/vocabulary.md`,
2), so the kit plays them itself, the same way for every application, and
no application writes an arm for one:

- **Each released output goes one of three ways,** as the application's
  one function for it says: to one of jig's peers, a `core::Peer`, which
  the kit plays; back to the root, a continuation its journal released (a
  connector's release, the root's own resumption), which the kit steps
  next as released; or to the application's own systems' fakes. What the
  kit gives the root, the engine's `Event`, goes through the application's
  other function, into the root's event.
- **The store** is the application's, since its rows and their encoding
  are its protocol layer's, on skein-kv's in-memory mode where its
  protocol layer has one. The kit submits each decision's commit to it
  whole, ticks, holds, fails, crashes and forks it, opens it at each start
  (`store::In::Opened`, with whether a generation is pending), carries the
  engine's loads and its switch to it and its answers back in the order it
  gives them (`engine/vocabulary.md`, 2.4), and reads jig's rows and the
  commits not yet durable out of it for the referee. The application's own
  loads, its connectors' records among them, are its own outputs.
- **Hosts** are scripted workers (`jig-fake-workers`) at the hosts' port.
  What the engine says to a host, `host::Down`, in the link's vocabulary or
  as one of the engine's own values, reaches the worker its channel names;
  what a worker says comes back as `host::In`: its hello, its link's
  reports, its turns, answers and losses, and its calls. A call that is one
  of jig's operations or reads the kit makes itself, decoded; any other is
  opaque, and the application's protocol's stand decodes it, so the kit
  links no codec of the application's and no smith (`jig/AGENTS.md`). A
  script takes the assignments whose brief it names, or the next one in
  order; a resumed run continues past what its transcript holds; a run
  may wait for any message or for a delegated task's result. It ends with
  the kit's own report, a failure or a park, or with an outcome only the
  application's protocol reads (a verdict, a change). The kit makes every
  scripted run's typed ending itself, in its one worker loop; the
  application's stand may add its parts to it (a pushed head, a typed
  result) before the kit records the ending's evidence and the root takes
  it. A story gives no ending of its own.
- **What the engine asks its application to put together or render** for
  a host (`Peer::Hosting`) the kit observes, then gives to the
  application's protocol's stand, whose answer comes back as the root's
  event (`engine/vocabulary.md`, 2.7).
- **Parties** are scripted parties (`jig-fake-parties`) at the parties'
  port: they sign in once the start opens, make their scripts' requests,
  retry a request with its key, and take what is delivered to them. A
  story's own act, read or watch goes through the kit too, which records
  its evidence before the root takes it. An application whose world plays
  a party another way, a client over its bytes, scripts no party and keeps
  that party's outputs as its own.
- **The accounts' component** answers a want with a grant for the
  scenario's validity and a close with its closing, and nothing else.
- **The application's port** tells the kit where the start stands: each
  phase as it begins, its refusal with its phase and first failure, and
  its opening, as the engine reports them (`application::Out`'s `Start`
  and `Refused`); the root releases them as it releases any other peer's
  output. At each opening the kit gives the scenario's opening inputs (its
  first period, its application's credentials), but a period the store
  already holds. `Drained` is evidence at the store's applied commit, and
  an act's answer and a project made are evidence of what was released.
- **Continuations:** `Peer::Resume` goes back to the engine as
  `Event::Resume`, at the place the journal released it; a root that
  keeps the resumption inside its own continuation gives it back as its
  own, as it does a connector's.
- **Time:** whenever the kit has no input to give, it asks the root what
  it owes now, a timer of jig's or of a connector's come due, or its own
  work held back, and steps it; a root that owes nothing is quiet. So
  timers fire when due, under the admission the root keeps, as its
  service fires them, and the scenario's clock moves by its iterations and
  its advances alone.
- **The cold start, its rehearsal and the store's evidence** are the
  kit's: a crash restarts a fresh root from the store's last durable
  commit and gives jig's peers and the application's fakes what the store
  holds; a store check rehearses a cold start on a fork, with fresh peers
  and fakes, until its switch, which it doesn't answer, or its opening
  where no switch comes, and reports the engine's refusal with its phase
  (`testing-fakes.md`, 1).

`jig_conformance::core` translates the core's rows and released outputs
into the referee's snapshot, and the kit observes jig's peers through it.
The store's view for the referee is made for a reader, from the rows as
they are, and never kept: `Got` changes rows outside commits, so a
commit's number doesn't name their state. `Observer::inbound` asks for
one only for an event whose check reads a row (a party's request, a
proposal of settings, a run's accepted proposal), and `Observer::submitted`
only for a commit that erases a task's activity or an ended task. A new
commit always has one.

The core's observer keeps keyed row evidence: submitted keys replace or
erase their contributions after durability. Receipts retain each contributing
row, and person spend sums current ledgers. Observations remain complete,
ordered snapshots once per commit, checked against whole-store projection
in focused tests. Cold observation reads current rows even without a new
commit; a missing feed or a bulk mutation rebuilds the projection whole.

### 5.2 The application's root, store and fakes

An application adopts the kit by naming its root, its store and its
fakes; the kit answers jig's peers itself:

- **Its root,** through the kit's `Application`, ordinary Rust as every
  world is (section 1): built from its configuration; stepped, one input
  or one commit's answer at a time; released, its journal's commits,
  outputs and stop in their order; asked what it owes now (5.1, time);
  reclaimed at the iteration's reclaim point
  (`skein/docs/foundation/programming-model.md`, 2 and 5.2); and its two
  functions, from its released output to where it goes and from the
  engine's `Event` into its own. Nothing else: no hook of its start, its
  rehearsal, its readiness or its timers.
- **Its store,** which the kit drives as 5.1 says, its rows read for the
  referee by the application's own projection of them into jig's.
- **Its systems' fakes and its protocol's stand,** built afresh from the
  configuration and the seed for every run and every rehearsal, never
  copied, since a fake's pending calls hold reply capabilities no copy
  may duplicate: they take the application's own outputs, decode a
  scripted worker's opaque call and add the application's parts to a
  scripted run's ending, with the root's state read as its service reads
  it, render what the engine asks of its
  protocol, say what their systems say unasked, report what they saw,
  and keep it across a cold start.
- **Its scenario's data:** its store's starting rows, its policy, its
  workers' and parties' scripts, its opening inputs, the accounts'
  validity and its heap ceiling, which the harness takes as it is built.

### 5.3 Why the kit plays them

- **The same promise, checked the same way.** An adapter that wrote jig's
  arms (the core's loads, the hosts' and parties' replies, the start's
  inputs) wrote them a little differently in each application: the first
  period sent at every opening or only once, `Drained` observed or not,
  timers fired from lists of their own. Played by the kit, a promise's
  evidence is the same in every application's world.
- **Why the store stays the application's:** its rows are its own
  records, encoded by its protocol layer; a map of jig's rows alone would
  check a store no deployment runs.
- **Why the stand stays the application's:** what a host's call and an
  answer to it carry is encoded by the application and, with agents, by
  smith, and the kit links neither.
- **Why time is asked of the root:** the root keeps admission, holding new
  work at its watermark, and knows its connectors' timers; a list of
  timers the kit fired on every advance would fire what isn't due and
  miss a connector's.
- **Why seven functions, not the draft's five**
  (`temper/docs/design/draft/jig-domain-api.md`, 12): beside its build,
  step, release and two translations, the root says what it owes now, for
  the reason above, and keeps its own reclaim point, where it frees what
  its iteration retired before the heap is read; neither is jig's to know.

## 6. The referee

jig's referee watches from outside (testing-strategy.md, section 7): what
the fakes saw, what the store made durable, and the facts the domain
emits, never a domain's state. Each promise of model.md, section 11
becomes observations:

- **Authority holds:** every effect a fake system saw is covered by the
  scenario's policy as it stood when the effect was decided, for the
  task that asked, or by a proposal whose acceptance the store made
  durable first; every effect whose kind has requirements saw, before
  it, a met verdict from each judge, each observed one within its
  freshness when decided, each guarded one still true when applied; the
  effect a fake observed is the effect the core decided, in kind and
  resources; nothing waits as a proposal that its proposer did not ask
  for: a run's `propose`, a step's proposal, a party's `Propose`, or a
  result's follow-ups.
- **Spend is bounded:** recorded spend never passes a task's budget,
  and actual spend, the fake LLM's own count, passes it by no more than
  the turns lost with workers allow.
- **Once, as each kind allows:** a keyed or conditional effect takes
  effect on its fake system at most once, late copies included; an
  idempotent one ends in the decided state; an unrecoverable one whose
  outcome was uncertain is never repeated before a person decides; every
  batch, and every compound request, is in the store whole or not at
  all; every uncertain entry is resolved, or held, within a bound
  however often the engine restarts.
- **Nothing ahead of its commit:** every effect a fake system saw, every
  assignment a host saw, every answer a party or a run saw, and every
  document a party's watch or read was given followed a durable commit
  that holds it; after a crash, nothing seen is missing from the store.
- **Order:** no task started before its dependencies were done and
  closed; no two runs held one resource's writer slot at once; no pool
  admitted a holder beyond the slots it was known to have; no task ended
  before its delegates.
- **Nothing lost:** liveness deadlines for every result to reach its
  requester, every person's words to reach their task or the task to end,
  every proposal to be decided, withdrawn, or waiting where a holder sees
  it; no turn a party has seen comes back unread, across its task's end
  and restarts (people/README.md, section 5).
- **Nothing written over:** no effect on an owned object that the
  application did not make it, but as a participant or through its
  connector's mechanics; no amendment or release made against a
  revision that had moved since the one its party, run or procedure
  named.
- **A run reads its revision:** every assignment a host saw carries the
  charter version of the revision its run was prepared under, and every
  task's revision in the store was the newest when it was made or
  moved; every change of settings is in the store whole or not at all,
  and a refused one left nothing.
- **Bounded:** each fixed scenario's measured heap peak stays under
  its named ceiling at every iteration (testing-strategy.md, section 6),
  and every story ends within its bound. The core world's empty closure
  uses `EMPTY_CLOSURE_HEAP_CEILING`, 1,300 bytes of additional heap.
  An uncapped queue grows from a floor of four entries, so one output
  need not allocate only one entry; the ceiling includes that growth.

## 8. What an application adds

- **its connectors' worlds,** each with its system's fake below and the
  root scripted above (connectors.md, section 15);
- **its conformance scenarios,** which are its stories: `ops`'s are
  `../examples.md`, section 7;
- **its system worlds,** if it has workers: its engine, its workers with
  their workspaces, and smith's agents, together;
- **its own tiers below the domain,** with its protocol layers.

## 9. Budgets

Every tier follows testing-strategy.md, 8.1: CPU budget, wall hard limit,
starved warning and the three-question repair rule.

jig's tests fit the suites' budgets (testing-strategy.md, section 8):
the focused suite runs a few cuts and seeds per scenario, the fuzzy
suite sweeps. jig's tests count against jig's budgets; an application's
conformance scenarios count against the application's. The stories of
the plumbing (operations alone and compound, a grace, task queries,
read positions, revisions named by runs and procedures) join the
scenarios of the worlds they belong to, a few cuts each in the focused
suite and swept with the rest in the fuzzy one: none needs a suite of
its own.

The core world's deletion, startup, effect-and-terminal, failed-commit
and decision-read stories keep their whole sweeps in fuzzy. Focused
chooses the decision, family-step, sign-in, chat, claim, effect and
terminal commits for what a crash there can lose. The store world's
commit cuts remain focused.

**Each world's binary sits in the layer of what its tests check**
(testing-strategy.md, 8.1; `tools/tiers/layers.md`), never of their
cost. The core's and the conformance world's stories are domain worlds
(section 2), so their binaries are placed in `domain`: the core world's
cuts over the simulated disk (file-operation cuts, generation and
isolation proofs, owner-set fixtures) are a binary of their own in
`simulated`, and the conformance world's HTTP settings carriage, with
`settings_proposals_wire`, stays in `protocol`. The client-protocol
world's byte and protocol stories are `protocol`'s and its native client
and service over simulated io `simulated`'s; the client world's and the
ops world's scripted domain stories are `domain`'s and their joint
compositions through the shipping components `protocol`'s. Referee
controls and pure functions (a parser's sweep, a bound's arithmetic, a
frame decoder over fixed replies) are `step`'s. A module whose tests
span tiers is split by test. A split keeps its binary's id for the part
most of its tests stay in, so that main's ledger still knows them. The
moved tests' CPU, as they cost when the split lands, plus the tenth the
layers' budgets were set with (`tools/tiers/budgets.md`, 6), goes with
them by a move line (`tools/tiers/budgets.md`, 10); a test in a new
binary past its new layer's reference takes a reason line naming what
it checks (`tools/tiers/references.md`, 2).

The stock profiles' room for a day of deciding requests is arithmetic
over both profiles in the configuration's step tests. Focused drives
one world to `Small`'s request bound and restarts it; fuzzy drives
`Standard`'s whole room under the request world's heap ceiling. Both
worlds check every answer, the last request and the first request's
replay after a cold restart.

The store's generation, registry, job, check and frame scenarios are focused tests
in `jig-store-world::suite`, on the simulated disk. Focused cuts each a few
times, chosen for what a cut there can lose: a first start's first directory
and its switch, a stray's first and last removal, the drop, the copy and the
switch of an upgrade, the seal and the check, a frame read's first and last file
operation, and the wires' commit that ends going back
(`../protocol/store/opening.md`, 2, step 8), cut before and after it is
durable: a commit the cut lost leaves going back open, which opens the previous
generation as it was, and the next start of the new sets opens the switched one
without running the job again and commits its wires; a durable one makes going back
refuse as committed. Their whole sweeps are under
`fuzzy::` in the same binary, each with its focused cuts' body. Layout,
manifest and admission cases are data rows of their behaviour's table;
copy mutations and check/switch cuts have one owner each. A sweep over
file operations holds its settled prefix once, forking at each
operation as section 4's sweeps do; where a crash has two branches
(going back, or recovering forward), each branch is a child forked from
the held prefix that takes the crash itself, rather than a prefix built
again for each; a fixture drawn from the cut's own seed is built per
cut. These are component-world scenarios, not a separate tier. `jig-test::process`
runs after landing: the process tier's paths through the shipped binary
against fakes, and nothing a step or world test can show
(`../protocol/service-testing.md`, 1). Startup and child-exit waits use
the shared real loop's `Deadline`, with the measured starvation verdict
(testing-strategy.md, 2.10); real live stories remain opt-in.

Settings' tests are priced so (engine/settings.md). Their step tests
are pure functions over a few settings, each well under a millisecond.
The core's world gains about a dozen focused scenarios (half with the
change, half with revisions and moves), the tasks child's and the
fleet's a few each, each as long as the scenarios beside it, a few cuts
each: about what the runtime projects' stories added, a small part of
the focused suite's budget. The fuzzy suite gains no sweep: a change
of settings, and a move, become two more operations its random worlds
draw, at the cost of the steps they take. Each change that adds them
measures both suites before and after on the gate; past a budget, it
asks the three questions in 8.1 in order, taking the measurements to
the user if neither placement nor an efficiency fix settles it, rather
than cutting the cover.

## 10. Open questions

- **How many cuts the focused suite takes** per scenario, and which: the
  commits around an effect, a claim and an answer are the likeliest to
  show a bug.
- **Coverage of the root's arms:** whether the harness should report
  which of the root's routes a suite never exercised, as transition
  coverage does for state machines.
- **A world's bare numbers** (7): the rows of
  `jig/docs/development/debt/D035-bare-numbers-in-worlds.md` take a name or say
  why the number is the point. A request's key stays literal: a retry repeats
  it, and its `[key; 16]` and reply token follow from it. A seed stays per file,
  naming its run.
- **Owned conformance observations** (5, 6): reducing snapshot copies needs
  an ownership design that keeps every referee check and complete ordered
  observations. Required cold restarts and independent public readback stay;
  cheaper construction is lower-layer work. Further naming and word-check
  savings below the roughly 2% per-story stopping rule stay deferred. The
  instruction pairs, overlapping shares and retained causes are in
  `temper/docs/development/limits-worlds.md`; changed-row-only verdicts
  cannot replace the whole observation contract.
- **Further world-cost repairs** (7, 9): which remaining representations and
  algorithms need to change for the focused suite to fit its CPU budget
  (`tools/tiers/budgets.toml`).
  Read whole-suite cost from the queue after landing, including fuzzy's moved
  core and store sweeps and `Standard` drive. A world's real first start and
  every story's cold restart stay; further changes to the product's catalogue
  construction are separate work. The protocol kit's socket walk may give
  way to an ordered set of active sockets only with the same cuts, seeded
  schedule and event order. A due agent's readiness is recomputed: a stored
  answer needs visible invalidation for every input, including clock-driven
  account and credential expiry. Apply testing-strategy.md, 8.1 in order;
  neither budgets nor build settings change to make a cost repair pass.
- **Smith's world kit** (7): `smith-agent-process-world` is a kit by name, as
  smith has no `testing/`. Default: as it stands, until a debt item of smith's
  names it.
- **More waits and tables** (`testing-fakes.md`, 1.1): whether the fleet's due tasks, the
  views' watchers, placed holds, inboxes and the people's flights join the
  inspection, and the tasks, people and conformance worlds call it.
  Default: not until a finding needs them.
