# Charters, tools and contracts

The core decides a run's charter in its own terms (../engine/executors.md, 1). Its
translation into smith's charter (smith's `domain/run-start.md`, 1.1; smith's
`protocol/charter.md`, section 2; the version,
`../../protocol/needs.md`, section 2), is in one place,
`jig-protocol-charter`, a function of jig's that links smith, which the
engine's protocol layer calls for every run, on workers and in the
engine alike, and which reads every run's result back by the path of
host tools' calls (`hub.md`, 8).

## 1. Assignment and delivery

Its `assignment` assembles that charter from the core's run charter, the brief and the run's sources, with the contract's policy, which is jig's, not an application's: a contract's text at most 1024 bytes and a change's `body` at most the contract's words, so a report is a setting of the application's, with the agent's outcome, which holds its title, its body and their framing together (smith's `protocol/limits-derivation.md`, 1.10), and the hub's `outcome_bytes` beside it, its checks required to pass, and the workspace tools the run's policy grants. Its `charter` translates what `assignment` assembled, decides `deliver`, and grants `modify` only to a run that can deliver: what a run writes leaves its workspace only by a delivery, so a run with no `deliver` inspects alone, whatever its policy says (a rail, not an instruction). A root calls them and decides none of it.

A Finite run takes `deliver` in one of two ways; an Open run never does (4):

- **A change among its outcomes:** with that change's fields and checks, as above. Its `finish` offers the change, the successful `no_change`, a verdict for each of the change contract's choices, named by its code as a verdict contract's are (`../tasks/README.md`, section 3), and a failure.
- **No change among them:** its outcomes hold a report, its policy's `modify` is set, and its root says its workspace delivers. The assembled charter's `delivers` carries that, as `conventions` carries its paths: a fact of the connectors' items (`../connectors.md`, section 10), false unless a root sets it, which grants nothing by itself. Its `deliver` takes a `title` of at most 1024 bytes and a `body` of at most the contract's words or 1024 bytes, whichever is larger, with its checks required to pass. Delivering isn't finishing: its `finish` offers its contract's forms alone, a report and a failure, and a delivery is no part of its result (smith's `domain/run-delivery.md`, 1.4).

Every other run has no `deliver`: a verdict's run, and a report's run whose policy withholds `modify` or whose root doesn't say its workspace delivers.

A run granted `deliver` by a change among its outcomes is also granted smith's `save` (smith's `domain/run-delivery.md`, 1.5), so that it can keep its work in progress, unchecked, before it asks a question; so is a Finite run in conversation whose `deliver` its root's `delivers` gave, a copy's holder (temper's `temper/docs/design/domain/copies/README.md`, 3); any other run whose `deliver` its root's `delivers` gave, and every other, is not. Like `deliver`, it is jig's decision, in `charter`.

Its `hosted` puts a run's whole hand-over together from the assignment the engine hands its protocol layer (the core's `Assignment`, `../engine/vocabulary.md`, 2.7), and so reads the brief's placed parts: the brief's sections with their titles, the charter, the start's messages with their senders and words, and the answered calls by their names. What a root gives it is its own: its tools, its endpoints, its deployment and its bounds. A place in the brief that an application offers no section for refuses the assignment. Its `message` puts together, the same way, a task's message to a run under way, with its sender and words. So a root that calls them renders no words, titles or a call's name, and the hub receives the same assignment from each. An application with a tool vocabulary of its own, as temper is (`temper/docs/design/protocol/components.md`), puts its hand-over together itself. An application that calls them checks, at its start and wherever its charters' settings are applied, that each charter it may assemble, its fixed parts under its policy with its brief's budget, fits the room its hosts give a charter, so an assembled charter always encodes (`../engine/decoding.md`, 8).

## 2. Instructions, tools and contracts

- **Instructions and brief:** the charter's instructions, and the brief's
  sections rendered as smith's titled sections, in order, the
  connectors' sections among them as their connectors render them.
- **Tools:** the task's tool families become smith's:

  | jig's family | In smith |
  |---|---|
  | inspecting, modifying, the shell | smith's inspect, modify and shell, when the run has a workspace, and modify only with `deliver`; on a program backend, the program's built-in tools of these families, each call asked of smith's policy through the program's permission prompt (smith's `protocol/programs-claude-code.md`, 1.3 and 1.4) |
  | sub-agents | smith's sub-agents; on a program backend, inspect only, each a program session of its own (smith's `protocol/programs-claude-code.md`, 1.10) |
  | the engine's tools (../engine/executors-tools.md, 1) | host tools, each declared with its schema, its description and whether it writes |
  | each connector's reads, and the effects and topics it offers to agents | host tools, declared by the application; its effects through the engine's `effect`, its topics through `subscribe` |
  | waiting, by its wake policy | smith's `wait` |
  | a delivery, by its result contract or by its policy and workspace, as above | smith's `deliver`, when the run has a workspace that delivers; and smith's `save`, with a change among its outcomes or in conversation, as above |

  Each host tool's schema and description are written once, with the
  function that decodes its calls and the one that renders its answers;
  a call's input is decoded into the core's or the connector's typed
  request, or answered as an error naming what is wrong. The engine's
  protocol layer decodes every call as it arrives, from every worker, the
  engine's own slots' too, before the fleet fences it, so no domain parses
  a call's input (`../../protocol/channel/owners.md`, 1.3;
  `../engine/decoding.md`, 2).
- **The engine's tools that act on tasks, `introduce` aside, speak a
  party's operations** (../engine/executors-tools.md, 1; ../people/acts.md, 1). Each host
  tool's input names what its operation names, as the run was shown it:
  - `delegate`: a batch, each task with what a party's `Create` names
    (../tasks/README.md, section 4);
  - `amend`: the task, its spec's revision, and the change; a change of
    priority alone names none;
  - `release`: the task, its hold's revision, and, for an effect held
    uncertain, whether to make it again;
  - `cancel`: the task, a reason, and a grace, if the run gives one;
  - `decide`: a proposal by its number, or an escalation with its hold's
    revision, and the choice, with a reason;
  - `propose`: the action, with a reason: a batch; an amendment, naming
    the revision as `amend` does; an effect of a kind a connector offers
    to agents; or a widening of the task's own authority;
  - `withdraw`: the proposal;
  - `subscribe`, `unsubscribe`, a task's own: a topic a connector offers
    to agents, a referenced task's state, or a timer; declared to no
    agent (`../model.md`, 12), and translated only for a run an earlier
    build declared them to.
- **A revision is shown before it is named** (../engine/executors-tools.md, 1): this
  translation renders each revision where the run sees it, and a call
  answered moved with what the task is now.
- **A connector's topics offered to agents** are declared by the
  application with its connector's host tools, each with its schema and
  description, as its offered effects are. A `subscribe` call naming one
  is decoded by the engine's protocol layer into the connector's typed
  topic, and checked as a read is: the task's tools hold `subscribe`, and
  a read grant covers the resources the connector says the topic
  concerns (../authority-checks.md, 1.5; ../connectors-facts.md, 1.3).
- **Result contracts** (../tasks/README.md, section 3) become smith's (smith's
  `domain/run.md`, 7.1): a report; a verdict, with its labels, fields and
  follow-ups; a connector's result, as a delivery the run must make
  through its workspace before it finishes, with the fields its workspace
  asks for, or a successful `no_change` verdict with bounded explanation
  and no fields or items; a failure. The no-change verdict maps to the
  task's distinct successful `NoChange` result, with no resource.
  The core judges a result again as it commits it
  (../tasks/lifecycle.md, 7).

## 3. Budget, models, waiting

- **Budget, models, waiting:** the run's budget, its turns, spend and
  time, its spend reserved from its task at its claim, in the
  deployment's unit, and its reserve of turns and time for finishing
  (smith's `domain/budget.md`, 1); its models, from its task's LLM choice,
  else its charter's phase that run takes
  (../tasks/models.md, 6 and 7), the main session's and those its sub-agents may
  use, each with its effort, on an endpoint named as the agent's
  configuration names it, with its window, its output and its prices
  (../engine/executors.md, 1); for each model's LLM provider, the account its check
  chose, whose grant says the source, and so the backend, since an
  endpoint names no account (../accounts-sources.md, 1; smith's
  `protocol/programs.md`, section 3); the charter's waiting time, and
  whether a run resumes its transcript or starts fresh.
- **A run's turns and time are each a bound or none** (temper's request
  of 2026-12-05: a chat's run, as Claude Code and Codex run, until the
  agent finishes or its person stops it). None, stored, sent and
  configured as 0, where 0 was refused before, sets no bound of the
  charter's own on that part: the settings' check holds a part above
  its reserve only where it is a bound; the fleet asks no host's bound
  for it, so any agent fits it; the run's charter carries 0 to smith,
  whose run takes the most its agent admits (smith's
  `smith/docs/design/domain/budget.md`, *Turns or time of none*), so
  the reserve and wind-down apply at that ceiling alone. An overlay
  naming 0 sets none, and a number a bound (`../engine/overlays.md`,
  1), so a deployment still bounds a charter whose default is none. A
  reader that shows a charter's run says "none" for it. Spend has no
  none: a run's spend stays bounded by its task's.
- **What a run carries of its models:** its main model and, of the
  models its sub-agents may use, those its run's phase's named part holds
  (`../engine/settings-catalogue.md`, 1; ../tasks/models.md, 8), by name, in its choice's
  or its phase's order; the others are its **models beyond the named**, in number
  order, each as its choice gives it, where its charter takes the rest;
  without it they are left out of the run. Where it has one, its charter
  carries the application's words for them in smith's `more`, and the
  application offers its read of them (temper's
  `temper/docs/design/domain/agent/tools.md`, 5); a run of a charter
  without the rest never has one. So a run's charter names the models
  its charter names, whatever the catalogue holds.
- **A model at a sub-agent's call** (`../../protocol/channel/records.md`,
  `model`): the core answers by the run's task, its LLM choice at its
  run's revision as its run takes it. A name among its models beyond the
  named is given its record as the run's start gives one (above): its
  effort and speed as the choice has them, its endpoint, window, output
  and prices, and the account the run's grants hold for its provider.
  Refused, each with its words: a name not among them, `model NAME is
  not one this run may give a sub-agent`; one the catalogue has
  withdrawn since, `model NAME is no longer offered`; one whose provider
  the run's grants hold no account for, `model NAME has no account this
  run may use`. It is a read: decided at once, kept in no named-call
  record, answered busy where the fleet's live calls are full, as a
  call is (`../../protocol/channel/records.md`, 1). The run's own
  checks of a record, its budget and its agent's limits, are smith's
  (smith's `domain/run.md`, 5.3).
- **A worker of a build without models given** (`model given` absent
  from its layout, `../../protocol/channel/layouts.md`, 4.1) is sent its
  run's charter as before: every model its sub-agents may use, carried,
  and no `more`, so a run it hosts offers what it offered. Such a
  charter is not what the room judged
  (`temper/docs/design/domain/agent/room.md`, 4.3): one that no longer
  fits that worker's allowance is refused as any charter that doesn't
  fit is (`temper/docs/design/domain/agent/room.md`, 3), for as long as
  a redeploy leaves such a worker connected.
- **What jig asks of smith's budget** (smith's `domain/budget.md`
  ): before each completion, its sub-agents' included, smith reserves
  that completion's most (its input at the highest input rate, its
  output at the output rate) from the run's budget, and returns the
  difference when the completion ends. When the ordinary part of the
  budget is spent, the run winds down on its reserve and finishes; a
  completion that does not fit what is left at all ends the run for its
  budget. All of it is inside the run, with no call to its host, so a
  run never spends past its budget (../authority-budgets.md, section 1). On a
  program backend, which makes its own completions, smith cannot reserve
  one first: the program may pass the ordinary part by one completion of
  its main model, which the reserve takes, and the run stops at its next
  turn (smith's `protocol/programs-claude-code.md`, 1.7, and `protocol/programs.md`, 7). Such a run's
  reserve holds one more of those completions (../authority-budgets.md, section 1),
  so it never spends past its budget either.
- **The core places no run smith would refuse.** A task whose budget
  cannot hold its run's reserve and one of its main model's most costly
  completions, and on a program backend one more again, is held for its
  budget (../authority-budgets.md, 1, and ../authority-checks.md, 1.3); the fleet admits no host whose agent
  cannot run the engine's charters, and places a run only on a host that
  declares its endpoints and where its sources are usable (../engine/fleet.md
  ). When a change of settings changes the charters (../engine/settings.md,
  3), the fleet judges its connected hosts afresh from what each
  declared at its hello: a host now short of a charter stays connected, its running
  attempts with it, and takes none of that charter's new runs; its next
  hello is admitted or refused as any is. The same admission decision is public as
  `jig_domain_fleet::shortfall`, using the core's owned
  `settings::fleet_needs::configured` requirements, so an application's startup can
  diagnose its prospective host before it says hello. A start smith refuses
  all the same fails its
  attempt as invalid, naming why (`hub.md`, 3).

## 4. Open compatibility

A task's ending (../tasks/lifecycle-endings.md, 2) is smith's mode for its run: a task its
result ends runs `Finite`, and one its requester ends runs `Open`. An
Open run is granted the wait and never delivery. A task its result ends
whose flags hold `conversation`, a conversation ended by its result,
runs `Finite` in conversation: its charter sets smith's `conversation`
(smith's `protocol/charter.md`, 2), so that its text replies park it as
an Open run's do while it keeps its Finite tools (temper's
`temper/docs/design/draft/archive/pair.md`, 3.2). Its result never ends it: a
run of it that finishes, with a result or a failure, parks the task
instead, the run's last words reaching its requester as a reply does,
and only its requester's cancel ends it (`../tasks/lifecycle.md`, 2;
temper's `temper/docs/design/draft/one-door.md`, 3.1). A closer's or a standing task's
run never is one. A worker whose agent's layout has no `conversation`
is never sent such a charter: its conversion refuses it, and the run
waits for a worker that has it, as for `speed`
(`../../protocol/channel/layouts.md`, 5.1).

An Open task's program path is admitted as a Finite task's is, since
smith runs an Open run on a program backend, keeping the program across
its turns (smith's `protocol/programs-claude-code.md`, 1.9): selection and the
claim's recheck judge its models and grants by the same view as any
task's, each source, account and host still checked and the binding
revalidated exactly.

Each admitted hello declares the program endpoint numbers its channel
serves, the engine host's among them, fixed for that channel. At most 64 distinct
numbers are admitted, whatever the number of models: the cap is kept
with the hello's other bounds, and the worker wire's ceiling is the
same. The wire and the domain each refuse a longer list, or one naming
a number twice, before keeping it, and a malformed list refuses the
channel without counting an agent short.

A refused agent start carries its typed cause, `StartCause::{Other,
Grants}`, apart from the operator's bytes. Either is an invalid start:
it spends a try of the permanent class, an assignment its host found
invalid (../tasks/lifecycle-holds.md, 1), as any invalid start but a refused transcript
does, so that a host that refuses the same start every time ends its
task's tries rather than spawning an agent for ever. No model gave
anything, so none is ever the invalid class, which is a result's. Its
words, the host's wording of smith's refusal (`jig-protocol-worker-agents`
words each kind of smith's invalid start, smith's `ripgrep` in smith's
own words, smith's `protocol/agent.md`, section 2) and then the tail of
the agent's error output, are the try's reason, their head within
`REASON_BYTES`: kept on its retry notice and, past the tries, as the
hold's words (../tasks/lifecycle-holds.md, 1), so a person sees why the
start was refused wherever a held task's cause is shown. An
agent that refuses a start for want of room, as smith does when it is
busy, says so (`FromAgent::StartBusy`), and the hub answers the start
refused busy, as at its entrance: no failure, placed again
(../engine/fleet.md).

An agent its host could not start for now, for a cause that is the
host's and neither the run's nor the agent's (temper's: its user's
locked-memory budget full), says so with words naming the cause and
what to do about it (`FromAgent::StartTransient`), in place of its
`Gone`. The hub answers the start as a transient preparation failure,
those words its detail (`hub.md`, 3): an infrastructure failure, whose
tries are its own and none of the agent's, whose backoff is the
longer, and whose retry notice and, past its tries, hold carry the
words (../tasks/lifecycle-holds.md, 1). It is not refused busy: a busy
refusal keeps the worker out of placement until one of its slots frees
(../engine/fleet.md, 2), which on a worker running nothing, whose
user's budget other programs hold, never comes; and a busy refusal
carries no words. A run cancelled before it keeps its cancellation, as
with `Gone`.
