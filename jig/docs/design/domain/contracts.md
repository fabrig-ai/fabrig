# The operations' contracts

2026-11-29. The shapes goal 19171's changes share while it builds [operations.md](operations.md): where the operations' values go, the act and its operations, authority's table, and the inputs an act enters by. No lasting document cites this one, and the goal's last change deletes it (`temper/docs/design/draft/design-economy.md`, 4.3). Paths are crates' `src/`; `p::` is `jig_domain_people`, `n::` `jig_domain_notes`, `ops::` `jig_domain_contract::ops`, `v::` `jig_domain_core_vocabulary`.

## 1. The values, moved down

- **What moves into `jig-domain-contract`:** every type that a variant of `p::Ask` or `p::Operation`, of `v::NamedAction` (but `ReadTask`, `Settings`, `PersonRead`, `ReadProposal`, `Recall` and `ProposeSettings`'s items), or of `ops::party::Act` names, transitively, and that the contract, skein-lib or `jig-domain-link` doesn't hold yet; and `n::Refusal`, with what it names. `p::Ask`, `p::Operation` and `v::NamedAction` themselves stay: the operations replace them. Each keeps its name, fields, derives and inherent methods, and is re-exported along its old path, so that no reader changes.
- **Where:** the people child's under `ops::party` (beside what is there), the notes child's under `ops::notes`, the tasks child's (`SubscriptionKind`) in `ops` beside the tasks' other values. A type that clashes with one already there keeps its module's path and its name.
- **What stays behind:** whatever decides or reads a child's state or limits (validation, sizing against `Limits`, admission, `Operation::into_ask`), as a free function of its old crate over the moved type. A method that names a type that can't move becomes such a function.
- **Not moved:** the settings' values (`v::settings::Item` and what it names): a settings set travels beside an act (section 4). `v::ProposalChoice` and `v::EscalationChoice`: the operations take the people's decisions, which mean the same (section 2).

## 2. The act

```rust
// jig_domain_contract::ops, beside its other values
pub struct Act { pub by: Actor, pub scope: crate::requests::ApplicationScope, pub ops: List<Op>, pub compound: bool }

pub enum Actor {
    /// Added by the deployment's change.
    Deployment { connector: crate::Connector, key: [u8; 16], reply: Option<ReplyTo> },
    /// Added by the party's change.
    Party { sign_in: u64, key: [u8; 16], reply: ReplyTo },
    /// Added by the run's change.
    Run { call: CallKey, reply: ReplyTo },
}
```

- `ops::Act` is this act; today's deployment act, `ops::party::Act`, goes once its operations are `Op`s, its uses taking `Act` with `Actor::Deployment`. `reply` is `None` for a connector's act, answered by `Released::Answered` under its key, and the application's reply for one the application makes.
- **Scope, by operation:** the project today's ask or act names; `Deployment` for an operation today's people admit in the deployment's scope (settings, a restore, moving to the newest, making a project, reissuing a service, pausing a worker, the deployment's key and account removal); `Own` for a party's own (seen, lift, its accounts' sign-in, sign-out and change). An application's request takes its request's scope. A run's act is in its task's project.
- **Shape:** a party's act holds one operation, or several of `Cancel`, `Move`, `Amend`, `Release`, `Message` (words) and `Stop` in a project, within `people.operations`, as `p::Ask::Compound` today; every other act holds one. Every other shape is refused as a compound past its operations is.
- **`compound`** is `true` for a party's compound, `p::Ask::Compound` today, one operation's included, and `false` for every other act; `Act::one` makes it `false`. It is part of what makes two acts equal under a key, so a compound of one and the same operation alone stay two requests, and it says how the act is answered and refused: a compound's outcomes in order and its refusal at a place, `at: 0` for a compound of one; an act that isn't one, none (operations.md, 1 and 5). An act with `compound` `false` and other than one operation, or `true` from any actor but a party, is refused as a compound past its operations is. Build every act that isn't a compound with `Act::one`, so that the field reaches no other change's literal. Decided 2026-11-29, answering the party's change: today's client may send a compound of one, kept apart on the wire and in the retained record, which an operation count can't say.

## 3. The operations

One `pub enum Op` in `ops`, a variant per operation, its fields as today's sources send them, without the project (the act's scope holds it):

| `Op` | Fields | Today |
|---|---|---|
| `Create` | `batch: Batch` | party `Ask::Create` (`Batch::People`); run `Event::Delegate`, `host::Decoded::Delegate` (`Batch::Tasks`) |
| `Delegate` | `task, batch: Box<[p::Member]>` | party `Ask::Delegate` |
| `Conclude` | `task` | party |
| `Message` | `task, kind: ops::MessageKind, words` | party `Ask::Say` (`Words`), `Ask::AnswerQuestion` (`Answer { question }`), `Operation::Message`; run `NamedAction::Message` |
| `Talk`, `Leave` | `task, words`; `task` | party |
| `Introduce` | `left, right` | run |
| `Amend` | `task, revision, change: Amending` | party `Ask::Amend`, `Operation::Amend` (`Amending::People`); run `NamedAction::Amend` (`Amending::Tasks`) |
| `Cancel` | `task, reason, grace: Option<Duration>` | party, `Operation::Cancel`; run `NamedAction::Control` |
| `Release` | `task, revision, again: Option<bool>` | party, `Operation::Release`; run |
| `Measure` | `task, revision` | party; run |
| `Stop`, `Move` | `task, reason` | party, `Operation::{Stop, Move}` |
| `MoveToNewest` | `revision` | party |
| `Lift` | `hold, revision, with_tasks` | party |
| `MarkRead` | `messages` | run |
| `Seen` | `seen: p::Seen` | party `Ask::MarkSeen` |
| `PauseWorker` | `worker, mode` | party |
| `Propose` | `proposed: Proposed, reason, as_holder: bool` | party `Ask::Propose` (`as_holder` false); run `NamedAction::{Propose, ProposeBatch, ProposeGoal, ProposeSettings}` |
| `Withdraw` | `proposal` | party; run `WithdrawProposal` |
| `DecideProposal` | `proposer: p::Proposer, proposal, decision: p::ProposalDecision, running: Option<p::Running>` | party; run (`Proposer::Task` of its `proposer`, its `choice`, no `running`) |
| `DecideEscalation` | `task, revision, decision: p::EscalationDecision` | party; run (its `choice`) |
| `TakePerson`, `HandBackPerson` | `task` | party |
| `AnswerPerson` | `task, revision, result: p::PersonResult` | party |
| `Subscribe`, `Unsubscribe` | `kind: SubscriptionKind`; `subscription` | run |
| `Note` | `entry: n::New, recalled: Option<u32>, records` | run |
| `NoteLines` | `entry: n::New, recalled, range: n::LineRange, records` | run |
| `EditNote` | `name, place: NotePlace, change: p::NoteChange` | party `Ask::EditNote` (`NotePlace::People`); run `NamedAction::NoteDelete` (`NotePlace::Notes`, `NoteChange::Delete`) |
| `ChangeSettings` | `against, digest, projects` | party `Ask::ChangeSettings`, and `Event::ChangeSettings` and `Event::ChangeModel`, their change carried |
| `Restore` | `revision, reason` | party |
| `MakeProject` | `name, policy, maker: Option<u64>` | party (`None`: the party itself); deployment `Act::MakeProject` |
| `Rename`, `RemoveProject`, `SetVisibility` | `name`; `grace`; `public` | party; `RemoveProject` the deployment too |
| `SetRoles`, `SetPool`, `ChangePolicy` | `holdings`; `person, budget`; `change` | party |
| `Adopt` | `adoption` | party; deployment |
| `MakeService`, `ReissueService` | `name, role`; `party` | party |
| `AccountSignIn`, `AccountSignOut`, `AccountChange` | `holder, provider`; `holder, source`; `holder, change` | party; `Event::Key`'s ask, its key carried |
| `AddKey`, `RemoveAccount` | `provider, join, digest`; `account` | deployment, the key carried |
| `Close` | `task, grace, reason` | deployment |
| `Application` | `connector, digest` | party `Ask::Application`, `Event::Application`, its value carried |

```rust
pub enum Batch { People(Box<[party::Member]>), Tasks(Box<[crate::procedures::Delegate]>) }
pub enum Amending {
    People { amendment: Box<party::Amendment>, release: Option<u64> },
    Tasks { amendment: Box<Amendment>, keep_parameters: bool },
}
pub enum Proposed {
    Batch(Batch),                                     // party `Action::Batch`; run `ProposeBatch`
    Goal { goal: Box<crate::procedures::Delegate>, priority: u32 },  // run `ProposeGoal`
    Settings { against: u32, digest: [u8; 32] },      // party `Action::Settings`; run `ProposeSettings`, its set carried
    Amend { task: u64, revision: u64, amendment: Box<party::Amendment> },  // party `Action::Amend`
    Task(ProposalAction),                             // run `Propose`
}
pub enum NotePlace { People(party::NoteScope), Notes(notes::Scope) }
```

- Field types are today's, by their contract paths once section 1 has moved them. A `Box` stays where today's variant boxes, and `Op` takes the `large_enum_variant` expectation `p::Ask` has, with its reason.
- `p::ProposalDecision` and `p::EscalationDecision` mean what `v::ProposalChoice` and `v::EscalationChoice` mean, and the run's change maps one to the other.
- A change that finds a variant it must reshape asks the goal first: every change after the deployment's builds on this table.

## 4. Authority's table

```rust
// jig_domain_authority
pub fn offered(by: &Actor, op: &Op) -> bool;
```

- `true` exactly where `operations.md`, 3 says: each actor's row, and for a party the `People` forms, for a run the `Tasks` and `Notes` forms (`Batch`, `Amending`, `NotePlace`, `Proposed::{Batch, Goal, Settings, Task}`), and for a party `Proposed::{Batch(People), Settings, Amend}`. Each change adds its actor's row with its actor: the deployment's change the deployment's, the party's change the party's, the run's change the run's.
- **Where it is called:** by the core, for every operation of an act, before any other check; an operation not offered refuses the act at it, *not offered*, in the answer its actor takes: a party's and the deployment's `Refusal::NotOffered`, a run's as a call unavailable, deciding nothing and keeping no record.

## 5. The inputs an act enters by

```rust
// jig_domain_core_vocabulary, beside `Event`
pub enum Carrying {
    Key(ops::Carried),                                  // a key in the secrets' store
    Settings(Box<settings::Change>),                    // `ChangeSettings`'s change
    Proposed(Box<settings::Proposed>),                  // `Propose`'s `Proposed::Settings` set
    Model(settings::catalogue::ModelAct),               // a model's act, made a `ChangeSettings` by the core
    Application { owner: Token, carried: Option<ops::Carried> },  // `Application`'s value, kept by its owner
}
// `Event::Act` takes this shape in place of today's:
Act { act: Box<ops::Act>, carrying: Option<Carrying>, models: Box<[Box<[u8]>]> },

// jig_domain_contract: `Up::Act` takes this shape in place of today's
Act { act: Box<ops::Act>, carried: Option<ops::Carried> },

// jig_domain_people: `Event::Act` takes this shape in place of today's `Act` and `ConnectorAct`
Act { act: Box<jig_domain_contract::ops::Act>, models: Box<[Box<[u8]>]> },
```

- `models` are the canonical names an act's selectors refer to, a party's alone, empty for any other actor (today's `p::Event::Ask`'s).
- **`Event::Act`** is the one input for an act made outside a port: a party's from the clients' component, the deployment's from the application, a run's from its application's root. The core checks the table, then takes a party's and the deployment's to the people child by `p::Event::Act`, and a run's to its call's admission.
- **A connector's** is `Up::Act`, its `Actor::Deployment` naming that connector; the engine refuses one naming another.
- **A run's decoded call**, the run's change: `host::Decoded::Act { completion: u32, position: u32, op: Box<ops::Op>, carrying: Option<Carrying> }` in place of `Decoded::Action` and `Decoded::Delegate`; the engine makes it the run's act once the fleet admits the call.
- **While the party's change runs,** today's party inputs (`p::Event::Ask`, `Event::Key`, `Event::ApplicationPart`, `Event::ChangeSettings`, `Event::ProposeSettings`, `Event::ChangeModel`, `Event::Application`) stay, each made a party's act by the core as it arrives, `p::Ask` with them; the change after it makes every producer send `Event::Act` and removes them.

## 6. Reads

- A run's read crosses as `host::Decoded::Read` and, from a root, as `Event::Read` with its reader; a party's as `Event::Read` with its reader. The read's change gives them their shape, and the changes after it read them from the code.
