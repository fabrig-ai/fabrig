//! Stored asks and their note and resource pieces (skein/docs/design/data/codec/maps.md, 3.3).
use super::compound::{decode_grace, encode_grace};
use super::{decode_numbers, decode_segments, domain, encode_numbers, encode_segments, wire};
use crate::generated::people as mapped;
use alloc::boxed::Box;
use jig_domain_contract::ops::{Amending, Batch, MessageKind, NotePlace, Op, Proposed};
use jig_domain_contract::requests::ApplicationScope::{self, Deployment, Own, Project};
use skein_lib::List;

pub(crate) fn note_change_to_record(
    value: &domain::NoteChange,
    limits: &wire::Limits,
) -> Result<wire::NoteChange, wire::Problem> {
    Ok(match value {
        domain::NoteChange::Correct { description, body, references, recalled } => {
            wire::NoteChange::Correct(wire::NoteChangeCorrect {
                description: description.clone(),
                body: body.clone(),
                references: encode_numbers(
                    references,
                    limits,
                    limits.parameter_bytes_value,
                    limits.note_change_correct_references,
                )?,
                recalled: *recalled,
            })
        }
        domain::NoteChange::Delete { recalled } => {
            wire::NoteChange::Delete(wire::NoteChangeDelete { recalled: *recalled })
        }
    })
}

pub(crate) fn note_change_to_domain(
    value: wire::NoteChange,
    limits: &wire::Limits,
) -> Result<domain::NoteChange, wire::Problem> {
    Ok(match value {
        wire::NoteChange::Correct(value) => {
            let wire::NoteChangeCorrect { description, body, references, recalled } = value;
            domain::NoteChange::Correct {
                description,
                body,
                references: decode_numbers(references, limits, limits.parameter_bytes_value)?,
                recalled,
            }
        }
        wire::NoteChange::Delete(value) => {
            let wire::NoteChangeDelete { recalled } = value;
            domain::NoteChange::Delete { recalled }
        }
    })
}

pub(crate) fn resource_name_to_record(
    value: &domain::ResourceName,
    limits: &wire::Limits,
) -> Result<wire::ResourceName, wire::Problem> {
    let domain::ResourceName { connector, path } = value;
    Ok(wire::ResourceName {
        connector: *connector,
        path: encode_segments(path, limits, limits.parameter_bytes_value, limits.resource_name_path)?,
    })
}

pub(crate) fn resource_name_to_domain(
    value: wire::ResourceName,
    limits: &wire::Limits,
) -> Result<domain::ResourceName, wire::Problem> {
    let wire::ResourceName { connector, path } = value;
    Ok(domain::ResourceName { connector, path: decode_segments(path, limits, limits.parameter_bytes_value)? })
}

pub(crate) fn adoption_to_record(
    value: &domain::Adoption,
    limits: &wire::Limits,
) -> Result<wire::Adoption, wire::Problem> {
    let domain::Adoption { resource, role, options } = value;
    Ok(wire::Adoption {
        resource: resource_name_to_record(resource, limits)?,
        role: mapped::resource_role_to_record(role),
        options: encode_segments(options, limits, limits.parameter_bytes_value, limits.adoption_options)?,
    })
}

pub(crate) fn adoption_to_domain(
    value: wire::Adoption,
    limits: &wire::Limits,
) -> Result<domain::Adoption, wire::Problem> {
    let wire::Adoption { resource, role, options } = value;
    Ok(domain::Adoption {
        resource: resource_name_to_domain(resource, limits)?,
        role: mapped::resource_role_to_domain(role),
        options: decode_segments(options, limits, limits.parameter_bytes_value)?,
    })
}

// Stop and Leave share their stored payload. Leave has no domain reason.
#[expect(clippy::too_many_lines, reason = "an exhaustive translation of stored asks")]
pub fn ask_to_record(value: &domain::PartyIntent, limits: &wire::Limits) -> Result<wire::Ask, wire::Problem> {
    let scope = value.scope;
    if value.compound {
        let project = project(scope)?;
        let mut operations = List::with_capacity(value.ops.len());
        for op in &value.ops {
            operations.push(operation_to_record(op, limits)?).expect("one row per operation");
        }
        return Ok(wire::Ask::Compound(wire::AskCompound { project, operations }));
    }
    let Some(value) = value.single() else { return Err(super::problem()) };
    Ok(match value {
        Op::Rename { name } => wire::Ask::Rename(wire::AskRename {
            project: project(scope)?,
            name: skein_codec::convert::text_to_record(name),
        }),
        Op::MakeProject { name, policy, maker: None } if scope == Deployment => {
            wire::Ask::MakeProject(wire::AskMakeProject {
                name: skein_codec::convert::text_to_record(name),
                policy: *policy,
            })
        }
        Op::Create { batch: Batch::People(batch) } => wire::Ask::Create(wire::AskCreate {
            project: project(scope)?,
            batch: batch_to_record(batch, wire::paths::ASK_CREATE_BATCH, limits)?,
        }),
        Op::Seen { seen } if scope == Own => {
            wire::Ask::MarkSeen(wire::AskMarkSeen { seen: mapped::seen_to_record(seen) })
        }
        Op::Application { connector, digest } => wire::Ask::Application(wire::AskApplication {
            scope: mapped::application_scope_to_record(&scope),
            connector: *connector,
            digest: *digest,
        }),
        Op::EditNote { name, place, change } => wire::Ask::EditNote(wire::AskEditNote {
            project: project(scope)?,
            name: *name,
            scope: match place.as_ref() {
                NotePlace::People(scope) => mapped::note_scope_to_record(scope, limits)?,
                NotePlace::Notes(_) => return Err(super::problem()),
            },
            change: note_change_to_record(change, limits)?,
        }),
        Op::MakeService { name, role } => wire::Ask::MakeService(wire::AskMakeService {
            project: project(scope)?,
            name: name.clone(),
            role: mapped::role_to_record(role),
        }),
        Op::Adopt { adoption } => wire::Ask::Adopt(wire::AskAdopt {
            project: project(scope)?,
            adoption: adoption_to_record(adoption, limits)?,
        }),
        Op::Stop { task, reason } => {
            wire::Ask::Stop(wire::AskStop { project: project(scope)?, task: *task, reason: reason.clone() })
        }
        Op::Cancel { task, reason, grace } => wire::Ask::Cancel(wire::AskCancel {
            project: project(scope)?,
            task: *task,
            reason: reason.clone(),

            grace: encode_grace(*grace),
        }),
        Op::Release { task, revision, again } => wire::Ask::Release(wire::AskRelease {
            project: project(scope)?,
            task: *task,
            revision: *revision,
            again: match again {
                Some(item) => {
                    let converted = *item;
                    Some(converted)
                }
                None => None,
            },
        }),
        Op::Measure { task, revision } => {
            wire::Ask::Measure(wire::AskMeasure { project: project(scope)?, task: *task, revision: *revision })
        }
        Op::TakePerson { task } => wire::Ask::TakePerson(wire::AskTakePerson { project: project(scope)?, task: *task }),
        Op::HandBackPerson { task } => {
            wire::Ask::HandBackPerson(wire::AskHandBackPerson { project: project(scope)?, task: *task })
        }
        Op::AnswerPerson { task, revision, result } => wire::Ask::AnswerPerson(wire::AskAnswerPerson {
            project: project(scope)?,
            task: *task,
            revision: *revision,
            result: mapped::person_result_to_record(result),
        }),
        Op::Move { task, reason } => {
            wire::Ask::MoveTask(wire::AskMove { project: project(scope)?, task: *task, reason: reason.clone() })
        }
        Op::DecideProposal { proposer, proposal, decision, running } => {
            wire::Ask::DecideProposal(wire::AskDecideProposal {
                project: project(scope)?,
                proposer: mapped::proposer_to_record(proposer),
                proposal: *proposal,
                decision: mapped::proposal_decision_to_record(decision),
                running: match running {
                    Some(item) => {
                        let converted = mapped::running_to_record(item);
                        Some(converted)
                    }
                    None => None,
                },
            })
        }
        Op::Message { task, kind: MessageKind::Words, words } => {
            wire::Ask::Say(wire::AskSay { project: project(scope)?, task: *task, words: words.clone() })
        }
        Op::Message { task, kind: MessageKind::Answer { question }, words } => {
            wire::Ask::AnswerQuestion(wire::AskAnswerQuestion {
                project: project(scope)?,
                task: *task,
                question: *question,
                words: words.clone(),
            })
        }
        Op::Amend { task, revision, change: Amending::People { amendment, release } } => {
            wire::Ask::Amend(Box::new(wire::AskAmend {
                project: project(scope)?,
                task: *task,
                revision: *revision,
                amendment: super::amendment_to_record(amendment, limits)?,
                release: match release {
                    Some(item) => {
                        let converted = *item;
                        Some(converted)
                    }
                    None => None,
                },
            }))
        }
        Op::SetRoles { holdings } => wire::Ask::SetRoles(wire::AskSetRoles {
            project: project(scope)?,
            holdings: {
                let source = holdings;
                let count = match u32::try_from(source.len()) {
                    Ok(count) => count,
                    Err(_error) => return Err(wire::paths::ASK_SET_ROLES_HOLDINGS.problem(skein_codec::Reason::Bound)),
                };
                let mut translated = List::with_capacity(count);
                for item in source.as_ref() {
                    let converted = mapped::holding_to_record(item);
                    assert!(translated.push(converted).is_ok(), "one output per source item");
                }
                translated
            },
        }),
        Op::ChangePolicy { change } => wire::Ask::ChangePolicy(wire::AskChangePolicy {
            project: project(scope)?,
            change: super::policy_change_to_record(change, limits)?,
        }),
        Op::SetPool { person, budget } => {
            wire::Ask::SetPool(wire::AskSetPool { project: project(scope)?, person: *person, budget: *budget })
        }
        Op::DecideEscalation { task, revision, decision } => wire::Ask::DecideEscalation(wire::AskDecideEscalation {
            project: project(scope)?,
            task: *task,
            revision: *revision,
            decision: mapped::escalation_decision_to_record(decision),
        }),
        Op::Propose { proposed, reason, as_holder: false } => wire::Ask::Propose(wire::AskPropose {
            project: if scope == Deployment
                && let Proposed::Settings { .. } = proposed
            {
                domain::DEPLOYMENT
            } else {
                project(scope)?
            },
            action: super::action_to_record(proposed, limits)?,
            reason: reason.clone(),
        }),
        Op::Withdraw { proposal } => {
            wire::Ask::Withdraw(wire::AskWithdraw { project: project(scope)?, proposal: *proposal })
        }
        Op::AccountSignIn { holder, provider } if scope == Own => wire::Ask::AccountSignIn(wire::AskAccountSignIn {
            holder: mapped::account_holder_to_record(holder),
            provider: *provider,
        }),
        Op::AccountSignOut { holder, source } if scope == Own => wire::Ask::AccountSignOut(wire::AskAccountSignOut {
            holder: mapped::account_holder_to_record(holder),
            source: *source,
        }),
        Op::AccountChange { holder, change } if scope == Own => wire::Ask::AccountChange(wire::AskAccountChange {
            holder: mapped::account_holder_to_record(holder),
            change: mapped::account_change_to_record(change)?,
        }),
        Op::ChangeSettings { against, digest, projects } if scope == Deployment => {
            wire::Ask::ChangeSettings(wire::AskChangeSettings {
                against: *against,
                digest: *digest,
                projects: {
                    count(projects.len(), wire::paths::ASK_CHANGE_SETTINGS_PROJECTS)?;
                    List::from_boxed(projects.clone())
                },
            })
        }
        Op::SetBudgets { budgets } if scope == Deployment => {
            wire::Ask::SetBudgets(wire::AskSetBudgets { budgets: mapped::budgets_to_record(budgets) })
        }
        Op::MoveToNewest { revision } if scope == Deployment => {
            wire::Ask::MoveToNewest(wire::AskMoveToNewest { revision: *revision })
        }
        Op::Lift { hold, revision, with_tasks } if scope == Own => {
            wire::Ask::Lift(wire::AskLift { hold: *hold, revision: *revision, with_tasks: *with_tasks })
        }
        Op::RemoveProject { grace } => {
            wire::Ask::RemoveProject(wire::AskRemoveProject { project: project(scope)?, grace: encode_grace(*grace) })
        }
        Op::Restore { revision, reason } if scope == Deployment => {
            wire::Ask::Restore(wire::AskRestore { revision: *revision, reason: reason.clone() })
        }
        Op::SetVisibility { public } => {
            wire::Ask::SetVisibility(wire::AskSetVisibility { project: project(scope)?, public: *public })
        }
        Op::Talk { task, words } => {
            wire::Ask::Talk(wire::AskSay { project: project(scope)?, task: *task, words: words.clone() })
        }
        Op::Leave { task } => {
            wire::Ask::Leave(wire::AskStop { project: project(scope)?, task: *task, reason: Box::new([]) })
        }
        Op::Conclude { task } => wire::Ask::Conclude(wire::AskConclude { project: project(scope)?, task: *task }),
        Op::Delegate { task, batch } => wire::Ask::Delegate(wire::AskDelegate {
            project: project(scope)?,
            task: *task,
            batch: batch_to_record(batch, wire::paths::ASK_DELEGATE_BATCH, limits)?,
        }),
        Op::PauseWorker { worker, mode } if scope == Deployment => wire::Ask::PauseWorker(wire::AskPauseWorker {
            worker: *worker,
            mode: mapped::worker_pause_mode_to_record(mode),
        }),
        Op::ReissueService { party } if scope == Deployment => {
            wire::Ask::ReissueService(wire::ServiceParty { party: *party })
        }
        Op::Create { .. }
        | Op::AskAbove { .. }
        | Op::Message { .. }
        | Op::Introduce { .. }
        | Op::Amend { .. }
        | Op::MoveToNewest { .. }
        | Op::SetBudgets { .. }
        | Op::Lift { .. }
        | Op::MarkRead { .. }
        | Op::Seen { .. }
        | Op::PauseWorker { .. }
        | Op::Propose { .. }
        | Op::Defer { .. }
        | Op::DeferHolding { .. }
        | Op::Subscribe { .. }
        | Op::Unsubscribe { .. }
        | Op::Note { .. }
        | Op::NoteLines { .. }
        | Op::ChangeSettings { .. }
        | Op::Restore { .. }
        | Op::MakeProject { .. }
        | Op::ReissueService { .. }
        | Op::AccountSignIn { .. }
        | Op::AccountSignOut { .. }
        | Op::AccountChange { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. }
        | Op::MakeStanding { .. }
        | Op::AmendStanding { .. }
        | Op::Close { .. } => return Err(super::problem()),
    })
}

#[expect(clippy::too_many_lines, reason = "an exhaustive translation of stored asks")]
pub fn ask_to_domain(record: wire::Ask, limits: &wire::Limits) -> Result<domain::PartyIntent, wire::Problem> {
    Ok(match record {
        wire::Ask::Rename(wire::AskRename { project, name }) => domain::PartyIntent::one(
            Project(project),
            Op::Rename { name: name_from_record(name, wire::paths::ASK_RENAME_NAME)? },
        ),
        wire::Ask::MakeProject(wire::AskMakeProject { name, policy }) => domain::PartyIntent::one(
            Deployment,
            Op::MakeProject { name: name_from_record(name, wire::paths::ASK_MAKE_PROJECT_NAME)?, policy, maker: None },
        ),
        wire::Ask::Compound(wire::AskCompound { project, operations }) => domain::PartyIntent {
            scope: Project(project),
            compound: true,
            ops: {
                let mut translated = List::with_capacity(operations.len());
                for item in operations.into_boxed() {
                    let converted = operation_to_domain(item, limits)?;
                    assert!(translated.push(converted).is_ok(), "one output per source item");
                }
                translated
            },
        },
        wire::Ask::Create(wire::AskCreate { project, batch }) => domain::PartyIntent::one(
            Project(project),
            Op::Create { batch: Batch::People(batch_to_domain(batch, limits)?) },
        ),
        wire::Ask::MarkSeen(wire::AskMarkSeen { seen }) => {
            domain::PartyIntent::one(Own, Op::Seen { seen: mapped::seen_to_domain(seen) })
        }
        wire::Ask::Application(wire::AskApplication { scope, connector, digest }) => {
            domain::PartyIntent::one(mapped::application_scope_to_domain(scope), Op::Application { connector, digest })
        }
        wire::Ask::EditNote(wire::AskEditNote { project, name, scope, change }) => domain::PartyIntent::one(
            Project(project),
            Op::EditNote {
                name,
                place: Box::new(NotePlace::People(mapped::note_scope_to_domain(scope, limits)?)),
                change: Box::new(note_change_to_domain(change, limits)?),
            },
        ),
        wire::Ask::MakeService(wire::AskMakeService { project, name, role }) => {
            domain::PartyIntent::one(Project(project), Op::MakeService { name, role: mapped::role_to_domain(role) })
        }
        wire::Ask::Adopt(wire::AskAdopt { project, adoption }) => {
            domain::PartyIntent::one(Project(project), Op::Adopt { adoption: adoption_to_domain(adoption, limits)? })
        }
        wire::Ask::Stop(wire::AskStop { project, task, reason }) => {
            domain::PartyIntent::one(Project(project), Op::Stop { task, reason })
        }
        wire::Ask::Cancel(wire::AskCancel { project, task, reason, grace }) => {
            domain::PartyIntent::one(Project(project), Op::Cancel { task, reason, grace: decode_grace(grace) })
        }
        wire::Ask::Release(wire::AskRelease { project, task, revision, again }) => domain::PartyIntent::one(
            Project(project),
            Op::Release {
                task,
                revision,
                again: match again {
                    Some(item) => {
                        let converted = item;
                        Some(converted)
                    }
                    None => None,
                },
            },
        ),
        wire::Ask::Measure(wire::AskMeasure { project, task, revision }) => {
            domain::PartyIntent::one(Project(project), Op::Measure { task, revision })
        }
        wire::Ask::TakePerson(wire::AskTakePerson { project, task }) => {
            domain::PartyIntent::one(Project(project), Op::TakePerson { task })
        }
        wire::Ask::HandBackPerson(wire::AskHandBackPerson { project, task }) => {
            domain::PartyIntent::one(Project(project), Op::HandBackPerson { task })
        }
        wire::Ask::AnswerPerson(wire::AskAnswerPerson { project, task, revision, result }) => domain::PartyIntent::one(
            Project(project),
            Op::AnswerPerson { task, revision, result: mapped::person_result_to_domain(result) },
        ),
        wire::Ask::MoveTask(wire::AskMove { project, task, reason }) => {
            domain::PartyIntent::one(Project(project), Op::Move { task, reason })
        }
        wire::Ask::DecideProposal(wire::AskDecideProposal { project, proposer, proposal, decision, running }) => {
            domain::PartyIntent::one(
                Project(project),
                Op::DecideProposal {
                    proposer: mapped::proposer_to_domain(proposer),
                    proposal,
                    decision: mapped::proposal_decision_to_domain(decision),
                    running: match running {
                        Some(item) => {
                            let converted = mapped::running_to_domain(item);
                            Some(converted)
                        }
                        None => None,
                    },
                },
            )
        }
        wire::Ask::Say(wire::AskSay { project, task, words }) => {
            domain::PartyIntent::one(Project(project), Op::Message { task, kind: MessageKind::Words, words })
        }
        wire::Ask::AnswerQuestion(wire::AskAnswerQuestion { project, task, question, words }) => {
            domain::PartyIntent::one(
                Project(project),
                Op::Message { task, kind: MessageKind::Answer { question }, words },
            )
        }
        wire::Ask::Amend(held) => {
            let wire::AskAmend { project, task, revision, amendment, release } = *held;
            domain::PartyIntent::one(
                Project(project),
                Op::Amend {
                    task,
                    revision,
                    change: Amending::People {
                        amendment: Box::new(super::amendment_to_domain(amendment, limits)?),
                        release,
                    },
                },
            )
        }
        wire::Ask::SetRoles(wire::AskSetRoles { project, holdings }) => domain::PartyIntent::one(
            Project(project),
            Op::SetRoles {
                holdings: {
                    let mut translated = List::with_capacity(holdings.len());
                    for item in holdings.into_boxed() {
                        let converted = mapped::holding_to_domain(item);
                        assert!(translated.push(converted).is_ok(), "one output per source item");
                    }
                    Box::from(translated)
                },
            },
        ),
        wire::Ask::ChangePolicy(wire::AskChangePolicy { project, change }) => domain::PartyIntent::one(
            Project(project),
            Op::ChangePolicy { change: super::policy_change_to_domain(change, limits)? },
        ),
        wire::Ask::SetPool(wire::AskSetPool { project, person, budget }) => {
            domain::PartyIntent::one(Project(project), Op::SetPool { person, budget })
        }
        wire::Ask::DecideEscalation(wire::AskDecideEscalation { project, task, revision, decision }) => {
            domain::PartyIntent::one(
                Project(project),
                Op::DecideEscalation { task, revision, decision: mapped::escalation_decision_to_domain(decision) },
            )
        }
        wire::Ask::Propose(wire::AskPropose { project, action, reason }) => {
            let proposed = super::action_to_domain(action, limits)?;
            let scope = if project == domain::DEPLOYMENT
                && let Proposed::Settings { .. } = &proposed
            {
                Deployment
            } else {
                Project(project)
            };
            domain::PartyIntent::one(scope, Op::Propose { proposed, reason, as_holder: false })
        }
        wire::Ask::Withdraw(wire::AskWithdraw { project, proposal }) => {
            domain::PartyIntent::one(Project(project), Op::Withdraw { proposal })
        }
        wire::Ask::AccountSignIn(wire::AskAccountSignIn { holder, provider }) => domain::PartyIntent::one(
            Own,
            Op::AccountSignIn { holder: mapped::account_holder_to_domain(holder), provider },
        ),
        wire::Ask::AccountSignOut(wire::AskAccountSignOut { holder, source }) => domain::PartyIntent::one(
            Own,
            Op::AccountSignOut { holder: mapped::account_holder_to_domain(holder), source },
        ),
        wire::Ask::AccountChange(wire::AskAccountChange { holder, change }) => domain::PartyIntent::one(
            Own,
            Op::AccountChange {
                holder: mapped::account_holder_to_domain(holder),
                change: mapped::account_change_to_domain(change)?,
            },
        ),
        wire::Ask::ChangeSettings(wire::AskChangeSettings { against, digest, projects }) => domain::PartyIntent::one(
            Deployment,
            Op::ChangeSettings { against, digest, projects: projects.into_boxed() },
        ),
        wire::Ask::SetBudgets(wire::AskSetBudgets { budgets }) => {
            domain::PartyIntent::one(Deployment, Op::SetBudgets { budgets: mapped::budgets_to_domain(budgets) })
        }
        wire::Ask::MoveToNewest(wire::AskMoveToNewest { revision }) => {
            domain::PartyIntent::one(Deployment, Op::MoveToNewest { revision })
        }
        wire::Ask::Lift(wire::AskLift { hold, revision, with_tasks }) => {
            domain::PartyIntent::one(Own, Op::Lift { hold, revision, with_tasks })
        }
        wire::Ask::RemoveProject(wire::AskRemoveProject { project, grace }) => {
            domain::PartyIntent::one(Project(project), Op::RemoveProject { grace: decode_grace(grace) })
        }
        wire::Ask::Restore(wire::AskRestore { revision, reason }) => {
            domain::PartyIntent::one(Deployment, Op::Restore { revision, reason })
        }
        wire::Ask::SetVisibility(wire::AskSetVisibility { project, public }) => {
            domain::PartyIntent::one(Project(project), Op::SetVisibility { public })
        }
        wire::Ask::Talk(wire::AskSay { project, task, words }) => {
            domain::PartyIntent::one(Project(project), Op::Talk { task, words })
        }
        wire::Ask::Leave(wire::AskStop { project, task, reason: _ }) => {
            domain::PartyIntent::one(Project(project), Op::Leave { task })
        }
        wire::Ask::Conclude(wire::AskConclude { project, task }) => {
            domain::PartyIntent::one(Project(project), Op::Conclude { task })
        }
        wire::Ask::Delegate(wire::AskDelegate { project, task, batch }) => {
            domain::PartyIntent::one(Project(project), Op::Delegate { task, batch: batch_to_domain(batch, limits)? })
        }
        wire::Ask::PauseWorker(wire::AskPauseWorker { worker, mode }) => domain::PartyIntent::one(
            Deployment,
            Op::PauseWorker { worker, mode: mapped::worker_pause_mode_to_domain(mode) },
        ),
        wire::Ask::ReissueService(wire::ServiceParty { party }) => {
            domain::PartyIntent::one(Deployment, Op::ReissueService { party })
        }
    })
}

fn project(scope: ApplicationScope) -> Result<u32, wire::Problem> {
    match scope {
        Project(project) => Ok(project),
        Own | Deployment => Err(super::problem()),
    }
}

fn operation_to_record(op: &Op, limits: &wire::Limits) -> Result<wire::Operation, wire::Problem> {
    Ok(match op {
        Op::Cancel { task, reason, grace } => wire::Operation::Cancel(wire::OperationCancel {
            task: *task,
            reason: reason.clone(),
            grace: encode_grace(*grace),
        }),
        Op::Move { task, reason } => {
            wire::Operation::MoveTask(wire::OperationMove { task: *task, reason: reason.clone() })
        }
        Op::Amend { task, revision, change: Amending::People { amendment, release } } => {
            wire::Operation::Amend(Box::new(wire::OperationAmend {
                task: *task,
                revision: *revision,
                amendment: super::amendment_to_record(amendment, limits)?,
                release: *release,
            }))
        }
        Op::Release { task, revision, again } => {
            wire::Operation::Release(wire::OperationRelease { task: *task, revision: *revision, again: *again })
        }
        Op::Message { task, kind: MessageKind::Words, words } => {
            wire::Operation::Message(wire::OperationMessage { task: *task, words: words.clone() })
        }
        Op::Stop { task, reason } => wire::Operation::Stop(wire::OperationStop { task: *task, reason: reason.clone() }),
        Op::Amend { change: Amending::Tasks { .. }, .. }
        | Op::AskAbove { .. }
        | Op::Message { .. }
        | Op::Create { .. }
        | Op::Delegate { .. }
        | Op::Conclude { .. }
        | Op::Talk { .. }
        | Op::Leave { .. }
        | Op::Introduce { .. }
        | Op::Measure { .. }
        | Op::MoveToNewest { .. }
        | Op::SetBudgets { .. }
        | Op::Lift { .. }
        | Op::MarkRead { .. }
        | Op::Seen { .. }
        | Op::PauseWorker { .. }
        | Op::Propose { .. }
        | Op::Withdraw { .. }
        | Op::DecideProposal { .. }
        | Op::DecideEscalation { .. }
        | Op::TakePerson { .. }
        | Op::HandBackPerson { .. }
        | Op::AnswerPerson { .. }
        | Op::Defer { .. }
        | Op::DeferHolding { .. }
        | Op::Subscribe { .. }
        | Op::Unsubscribe { .. }
        | Op::Note { .. }
        | Op::NoteLines { .. }
        | Op::EditNote { .. }
        | Op::ChangeSettings { .. }
        | Op::Restore { .. }
        | Op::MakeProject { .. }
        | Op::Rename { .. }
        | Op::RemoveProject { .. }
        | Op::SetVisibility { .. }
        | Op::SetRoles { .. }
        | Op::SetPool { .. }
        | Op::ChangePolicy { .. }
        | Op::Adopt { .. }
        | Op::MakeService { .. }
        | Op::ReissueService { .. }
        | Op::AccountSignIn { .. }
        | Op::AccountSignOut { .. }
        | Op::AccountChange { .. }
        | Op::AddKey { .. }
        | Op::RemoveAccount { .. }
        | Op::MakeStanding { .. }
        | Op::AmendStanding { .. }
        | Op::Close { .. }
        | Op::Application { .. } => return Err(super::problem()),
    })
}

fn operation_to_domain(record: wire::Operation, limits: &wire::Limits) -> Result<Op, wire::Problem> {
    Ok(match record {
        wire::Operation::Cancel(wire::OperationCancel { task, reason, grace }) => {
            Op::Cancel { task, reason, grace: decode_grace(grace) }
        }
        wire::Operation::MoveTask(wire::OperationMove { task, reason }) => Op::Move { task, reason },
        wire::Operation::Amend(record) => {
            let wire::OperationAmend { task, revision, amendment, release } = *record;
            Op::Amend {
                task,
                revision,
                change: Amending::People {
                    amendment: Box::new(super::amendment_to_domain(amendment, limits)?),
                    release,
                },
            }
        }
        wire::Operation::Release(wire::OperationRelease { task, revision, again }) => {
            Op::Release { task, revision, again }
        }
        wire::Operation::Message(wire::OperationMessage { task, words }) => {
            Op::Message { task, kind: MessageKind::Words, words }
        }
        wire::Operation::Stop(wire::OperationStop { task, reason }) => Op::Stop { task, reason },
    })
}

fn count(len: usize, path: wire::Path) -> Result<u32, wire::Problem> {
    match u32::try_from(len) {
        Ok(count) => Ok(count),
        Err(_) => Err(path.problem(skein_codec::Reason::Bound)),
    }
}

fn batch_to_record(
    batch: &[domain::Member],
    path: wire::Path,
    limits: &wire::Limits,
) -> Result<List<wire::Member>, wire::Problem> {
    let mut rows = List::with_capacity(count(batch.len(), path)?);
    for member in batch {
        rows.push(super::member_to_record(member, limits)?).expect("one row per member");
    }
    Ok(rows)
}

fn batch_to_domain(batch: List<wire::Member>, limits: &wire::Limits) -> Result<Box<[domain::Member]>, wire::Problem> {
    let mut members = List::with_capacity(batch.len());
    for row in batch.into_boxed() {
        members.push(super::member_to_domain(row, limits)?).expect("one member per row");
    }
    Ok(members.into_boxed())
}

fn name_from_record(name: Box<[u8]>, path: wire::Path) -> Result<Box<str>, wire::Problem> {
    match skein_codec::convert::text_to_domain(name) {
        Ok(name) => Ok(name),
        Err(reason) => Err(path.problem(reason)),
    }
}
