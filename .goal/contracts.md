# J18's contracts

The shapes this goal's changes share and no lasting document keeps (`temper/docs/design/draft/design-economy.md`, 4.3). The lasting rules are jig's `jig/docs/design/domain/engine/peers.md`, 1 and 5.2, `jig/docs/design/domain/connectors-procedures.md`, 1.8, `jig/docs/design/domain/connectors.md`, 3.3, `jig/docs/design/domain/engine/README.md`, 3, and temper's `temper/docs/design/domain/root.md`, 2 and 10. Each jig change below makes a shape; the temper change after it uses it. A field's or case's name is the jig change's to choose; what it carries binds.

## 1. The children's values

- `jig_domain_core_vocabulary::{tasks, people, fleet, accounts, authority, brief, notes, views}`, each re-exporting the child's values by name along its paths, and `jig_domain_core::{same}` re-exporting each whole. `jig_domain_core::test_access::core(&Engine) -> &Core`, gated. (Change 27124; 27129 moves temper's crates that read no state.)

## 2. A task's context and its procedures' lifecycle

The jig change for this section: the contract's `RunContext` (`jig/crates/jig-domain-contract/src/ops/activation.rs`) becomes a task's facts, and the procedures' asks tell a connector its tasks' lifecycle.

- **`RunContext` carries, beside what it carries today,** read in the decision that makes it:
  - lineage: the task's root and depth; its nearest tracked ancestor (the goal), if any, with that goal's number, spec words, executor kind and how it ends (`ended_by`, closer flag);
  - lifecycle: its phase, with a hold's why, source, account and the wall it began; its revisions (hold, spec, person); its placement (`placed`); why it is due (`due_reason`); the walls of its phase and last activity;
  - inbox: the offered inbox's raw position (what `procedure_offered` answers), and its questions (number, the party asked, the answerer);
  - spec and work: its spec's parameters and revision beside its words; its recipe binding (the work's name and revision, its recipe and the recipes it may name);
  - tree: `DelegateState` gains each delegate's executor and contract beside its phase and revisions; the count of its ended delegates; its dependencies' started-from marks and what it waits on (`waiting_on`);
  - delegation: the tasks left to it, beside its authority and numbers;
  - subscriptions: its subscriptions' numbers and topics.
- **`procedures::Ask` gains notifications** (no answer), each with the task's `RunContext` as the decision finds it, for every procedure task of the connector: made, messaged (a message let through), held (and why), released from a hold, closing (and why: cancelled, failed, finishing), ended (with its ending and result), and restored (each live procedure task once, after `lifecycle::Ask::Restore` loads the connector's records and before anything else is asked of it). `Start` stays the step offered; `StepMade` names the tasks the step made and each question credit it made, beside its spec revisions; `StepRefused` stays.
- **Order:** within one decision, in the order the core makes the transitions, each once; a step's `StepMade` or `StepRefused` before the lifecycle notifications its operations caused.

## 3. Holds on a connector's resources

The jig change for this section, in `jig/crates/jig-domain-contract/src/resources.rs` and the core's holds' routes:

- `resources::Ask` tells the connector each hold taken and released on its resources and each writer slot taken and freed, naming the task, the resource and, for a writer, the entry (`Hold` stays the taking). At its restoration, after `lifecycle::Ask::Restore` and before anything else is asked of it, each hold and writer slot standing on its resources is told once, as taken. So the connector knows each of its resources' holders from these alone (decided 2026-11-30, on task 27165's question 256065: no snapshot per ask, since jig doesn't interpret a resource's parameters and the notifications already keep the connector's record current).
- The holdings asks (`Holdings`, `DelegateHoldings`, `ProcedureHoldings`) carry, per member, its parent's lineage (the chain of requesters to its root); the holder of a resource the member names the connector takes from its own record.
- A writer slot is told as `resources::Ask::WriterTaken { writer: Writer, task: Option<u64> }` (and its freeing alike): live takes and frees, and restored runs' slots, name the task; a restored effect's slot names its entry alone, `task: None`, since its connector owns the outbox row for that entry, keyed by jig's task numbers. Restore gains no exchange, and `projections::Up::Outbox` stays as it is; storing the writer's task in the effect slot is for later (the requester's ruling, 2026-11-30, on question 256129, which replaces the projection's carrying its goal decided on question 256065).
- `Up::Resources` taking a writer slot is judged by the core as `effect_writer_ready` judges it today, refused with why; no connector checks it ahead.

## 4. Calls, application requests and hosting

The jig change for this section, in `jig/crates/jig-domain-contract/src/requests.rs`, the hosting port (`jig/crates/jig-domain-core-vocabulary/src/engine/`) and the core's call routes; after section 2's change, whose `RunContext` it carries:

- `requests::Ask::Call` and `requests::Ask::Asked` (a run's application request) carry the calling task's `RunContext` and its delegation (project, requester, authority, numbers, tasks left), and a call's record's disposition (fresh, unsettled with its effect's part, settled with its rendered bytes). `requests::Ask::Decide`, a party's application request naming no task, carries the requesting party's login, kind and roles in the request's scope (decided 2026-11-30, on task 27174's question 256074).
- A staged connector call's admission is described by jig's typed values (its authority, a note's scope, a connector's read or write, a named charter or model choice), the application's own routes keeping only its translation and rendering.
- The core fences and judges before it asks: a call's run proof and attempt, its room, its replay from its record (answered from the record, never asked again), a tool's authority, a note's readability, a connector's read and a run's write admission, an LLM choice; a refusal carries authority's findings and the names its words need (a refused producer charter, a person's role).
- What the engine asks a root to put together or render (`Peer::Hosting`) carries the facts the rendering reads: a settings read's inventory (the caller's project, the head revision, the project's members with kind and identity, the run's payer and its model offer); a claimed run's or a job's contract kind, executor kind and requester, which the root keeps with the run in flight for decoding its results.
- A host's record the engine gives back (live text, a relay) carries its attempt and revision, and a worker's admission its channel and reply bound.
- `lifecycle::Ask::Adopt` names the application request it answers, if any.

## 5. Parts and pages

The jig change for this section, in `jig/crates/jig-domain-contract/src/parts.rs`, the reads (`jig/crates/jig-domain-core-vocabulary/src/reads/`) and the core's parts and reads routes:

- `parts::Ask::Plan`'s preparation carries the charter's workspace policy (tools, inspect, modify, shell) and one run-wide write verdict: the same budget, account and credential checks with no effects, and a refusal where the charter forbids modifying; each write's own checks stay at the claim, where the connector's named writes are judged again as they are made (`jig/docs/design/domain/engine/preparation.md`, 4), with no judgement of a candidate write between the plan and the workspace (the requester's ruling, 2026-11-30, on question 256118); `Claim` and `Claimed` carry a job's requester and executor kind.
- A task line's row (`PartsAsk`'s rows) carries what a line's part shows: its requester chain to its tracked goal and milestone, its executor, its hold's why and since, its delegates (number, tracked, order), its live and ended delegate counts, its ended counts and spend, its requester's member name.
- `parts::Ask::Public` carries the admitted goals beside the authorized tasks; `Peer::Party`'s need arrived carries its project's name.
- **The application's read for a party:** a `Read` whose reader is the application acting for a party the ask names (a document's watcher, a read's party), answered under that party's visibility and returned to the application, held as a party's answer is. A page of jig's state the root builds reads by it, and an answer the page needs that today's `Read` answers lack gains it.

## 6. Settings judgements

The jig change for this section, in `jig/crates/jig-domain-contract/src/settings.rs` and the core's settings routes: `settings::Ask::Judge`, `Restore` and `Keep` carry what the application's judgement of its kinds reads at the revision judged: the projects (number, open), the staged and current templates, charters and charter sets, the models' catalogue, the rules (minimum run spend among them), the applications' follows; the roster of the edit's scope, each member's number, kind and roles, since an application's edit is opaque to jig and a person absent from it is no member there; and the deployment's charters (offered and made, with their overlays and parts). A charter's room is the engine's to judge (`jig/docs/design/domain/engine/peers.md`, 5.1 and 5.2): temper's own room preflights go in its later change, relying on the engine's refusal (decided 2026-11-30, on task 27181's question 256094).

Two jig changes complete it before temper's settings judgement moves (decided 2026-11-30, on task 27219's question 256300, from 27181's report):

- **Every settings fact temper's judgement reads.** `Facts` carries, beside the above, the tasks an edit of the application's kinds may name: each live labelled task of the edit's scopes (number, project, label, phase); for an edit whose scope is the deployment, each project's roster too; and each member's identities where the judgement joins a member to the forge by them. A settings connector is told the revision's `Facts` at the start, after its defaults are taken, and with each revision accepted, jig's own edits among them, as a notification of its own, so what it supplies or keeps from settings (charters at catch-up, restored repairs, worker figures, limit settings) takes it from there.
- **A charter's room judged whole by the engine.** The engine's room check covers what temper's preflights check today: a charter changed through a capability it links, a run's proposal, the fixed owned part and the rendered brief's least room, in plain sizing terms the root gives in its configuration (a host part's costs, the least room), at every entrance that changes a charter (a party's act, a run's proposal, the start's load). Its refusal is typed, carrying what the words name (the charter, its room and bound, the failing measure), and the root renders today's words from it.
- **A run's facts for its calls.** The multipart settings call reads, before any settings ask, whether the calling run asks, the runs standing at the start, which runs have ended and the call project's signers. Section 4's call facts and section 2's restoration carry none of these, since a roles save is the people's and not a settings revision, and the procedures' restoration tells procedure tasks alone. A third jig change carries them (decided 2026-11-30, on task 27219's question 256596). `requests::Caller` carries the calling run's tool families (`tasks::Tools`, as its charter's policy holds them when the call is decided) and the call project's roster (each member's number, kind and roles, in `settings::Roster`'s form). The root is told each run proof standing at the start once, after `lifecycle::Ask::Restore` and before any call (task, attempt, tool families), and each run proof the core drops (task, attempt). temper's held parts and restart guard are its own records, keyed by those task and attempt numbers.

## 7. The application's port

The jig change for this section, in `jig/crates/jig-domain-core-vocabulary/src/engine/application.rs` and the core's start and settings routes: `Peer::Application` carries what temper's service and shell read today of the core: at the start, a link the start couldn't make (a proof's or a charter's), the settings kept and unnamed, each connector caught up; the models' catalogue and the settings' head revision as they change; a project's funding period (began, next, period spend) at the open and with a project made; the deployment's numbers and the transcript bytes where the shell's status shows them.

A second jig change completes it (decided 2026-11-30, on task 27220's question 256244), since the calendar and the root's journal preflight read what that one doesn't say. The application is told a project's funding as it changes, never asked for it: `FundingPolicy { project, period_spend: Option<u64> }` at the open for each project with a policy, whether or not its first period is open, and whenever a project's policy is made, edited so its period spend changes, or removed (`None`); `FundingPeriod` also whenever the core opens a project's period from `In::Period`, so the root's latest period is current for a first source's replay. The root keeps both by project number and the calendar takes its spend from them. `Out::Status` gains `header_pending`, true where the core's counters need a deployment header the next seal writes (a fresh store's first header among them), so the root's preflight before `engine::seal` and its stopping check ask `In::Status` rather than reading the counters.

## 8. The last change

After every other: `Engine::core` goes; temper's `Domain` accessors to the core and its tasks go; tests read through `test_access::core`; `temper-engine-domain`, `-forge`, `-see`, `-translate`, `-views` and `-ways` name the children through the vocabulary; `jig-boundary`'s manifest check covers the workspace; counts 3 to 6 read 0.
