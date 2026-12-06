//! Forge application refusals at the family's embedded people-store version.
use jig_domain_core_vocabulary::people as p;
use jig_protocol_store::people_v17 as w;
use skein_lib::Wall;
pub(super) fn encode_failure_class(value: p::FailureClass, _l: &w::Limits) -> w::FailureClass {
    match value {
        p::FailureClass::Transient => w::FailureClass::Transient,
        p::FailureClass::Permanent => w::FailureClass::Permanent,
        p::FailureClass::Run => w::FailureClass::Run,
        p::FailureClass::Agent => w::FailureClass::Agent,
        p::FailureClass::Lost => w::FailureClass::Lost,
        p::FailureClass::Invalid => w::FailureClass::Invalid,
        p::FailureClass::Infrastructure => w::FailureClass::Infrastructure,
    }
}
pub(super) fn decode_failure_class(value: w::FailureClass) -> p::FailureClass {
    match value {
        w::FailureClass::Transient => p::FailureClass::Transient,
        w::FailureClass::Permanent => p::FailureClass::Permanent,
        w::FailureClass::Run => p::FailureClass::Run,
        w::FailureClass::Agent => p::FailureClass::Agent,
        w::FailureClass::Lost => p::FailureClass::Lost,
        w::FailureClass::Invalid => p::FailureClass::Invalid,
        w::FailureClass::Infrastructure => p::FailureClass::Infrastructure,
    }
}
pub(super) fn encode_hold_reason(value: &p::HoldReason, l: &w::Limits) -> w::HoldReason {
    match value {
        p::HoldReason::Exceeded(value) => {
            w::HoldReason::Exceeded(w::Exceeded { bound: encode_bound(value.bound), value: value.value })
        }
        p::HoldReason::Failures { class } => {
            w::HoldReason::Failures(w::HoldReasonFailures { class: encode_failure_class(*class, l) })
        }
        p::HoldReason::Circle => w::HoldReason::Circle,
        p::HoldReason::Waited => w::HoldReason::Waited,
        p::HoldReason::Stalled => w::HoldReason::Stalled,
        p::HoldReason::Dependency { task } => w::HoldReason::Dependency(w::HoldReasonDependency { task: *task }),
        p::HoldReason::Stopped => w::HoldReason::Stopped,
        p::HoldReason::Placed { hold } => w::HoldReason::Placed(w::HoldReasonPlaced { hold: *hold }),
        p::HoldReason::Drift => w::HoldReason::Drift,
        p::HoldReason::Effects => w::HoldReason::Effects,
        p::HoldReason::EffectFailed => w::HoldReason::EffectFailed,
        p::HoldReason::Uncertain { entry } => w::HoldReason::Uncertain(w::HoldReasonUncertain { entry: *entry }),
        p::HoldReason::Budget => w::HoldReason::Budget,
        p::HoldReason::Deadline => w::HoldReason::Deadline,
        p::HoldReason::HoldsWaited => w::HoldReason::HoldsWaited,
        p::HoldReason::ResourceUnavailable => w::HoldReason::ResourceUnavailable,
        p::HoldReason::ResourceAccess => w::HoldReason::ResourceAccess,
        p::HoldReason::PoolLost { pool } => w::HoldReason::PoolLost(w::HoldReasonPoolLost { pool: *pool }),
        p::HoldReason::Procedure => w::HoldReason::Procedure,
    }
}
pub(super) fn decode_hold_reason(value: w::HoldReason) -> p::HoldReason {
    match value {
        w::HoldReason::Exceeded(value) => {
            p::HoldReason::Exceeded(p::Exceeded { bound: decode_bound(value.bound), value: value.value })
        }
        w::HoldReason::Failures(value) => p::HoldReason::Failures { class: decode_failure_class(value.class) },
        w::HoldReason::Circle => p::HoldReason::Circle,
        w::HoldReason::Waited => p::HoldReason::Waited,
        w::HoldReason::Stalled => p::HoldReason::Stalled,
        w::HoldReason::Dependency(value) => p::HoldReason::Dependency { task: value.task },
        w::HoldReason::Stopped => p::HoldReason::Stopped,
        w::HoldReason::Placed(value) => p::HoldReason::Placed { hold: value.hold },
        w::HoldReason::Drift => p::HoldReason::Drift,
        w::HoldReason::Effects => p::HoldReason::Effects,
        w::HoldReason::EffectFailed => p::HoldReason::EffectFailed,
        w::HoldReason::Uncertain(value) => p::HoldReason::Uncertain { entry: value.entry },
        w::HoldReason::Budget => p::HoldReason::Budget,
        w::HoldReason::Deadline => p::HoldReason::Deadline,
        w::HoldReason::HoldsWaited => p::HoldReason::HoldsWaited,
        w::HoldReason::ResourceUnavailable => p::HoldReason::ResourceUnavailable,
        w::HoldReason::ResourceAccess => p::HoldReason::ResourceAccess,
        w::HoldReason::PoolLost(value) => p::HoldReason::PoolLost { pool: value.pool },
        w::HoldReason::Procedure => p::HoldReason::Procedure,
    }
}
pub(super) fn encode_moved(value: &p::Moved, l: &w::Limits) -> w::Moved {
    match value {
        p::Moved::PlacedHold { revision } => w::Moved::PlacedHold(w::MovedPlacedHold { revision: *revision }),
        p::Moved::Hold { revision, reason } => {
            w::Moved::Hold(w::MovedHold { revision: *revision, reason: encode_hold_reason(reason, l) })
        }
        p::Moved::Spec { revision } => w::Moved::Spec(w::MovedSpec { revision: *revision }),
        p::Moved::Person { revision } => w::Moved::Person(w::MovedPerson { revision: *revision }),
        p::Moved::Note { revision } => w::Moved::Note(w::MovedNote { revision: *revision }),
    }
}
pub(super) fn decode_moved(value: w::Moved) -> p::Moved {
    match value {
        w::Moved::PlacedHold(value) => p::Moved::PlacedHold { revision: value.revision },
        w::Moved::Hold(value) => p::Moved::Hold { revision: value.revision, reason: decode_hold_reason(value.reason) },
        w::Moved::Spec(value) => p::Moved::Spec { revision: value.revision },
        w::Moved::Person(value) => p::Moved::Person { revision: value.revision },
        w::Moved::Note(value) => p::Moved::Note { revision: value.revision },
    }
}
pub(super) fn encode_party(value: &p::Party, _l: &w::Limits) -> w::Party {
    match value {
        p::Party::Person(value) => w::Party::Person(w::PartyPerson { value: *value }),
        p::Party::Task(value) => w::Party::Task(w::PartyTask { value: *value }),
        p::Party::Deployment { project } => w::Party::Deployment(w::PartyDeployment { project: *project }),
    }
}
pub(super) fn decode_party(value: w::Party) -> p::Party {
    match value {
        w::Party::Person(value) => p::Party::Person(value.value),
        w::Party::Task(value) => p::Party::Task(value.value),
        w::Party::Deployment(value) => p::Party::Deployment { project: value.project },
    }
}
pub(super) fn encode_ending(value: &p::Ending, l: &w::Limits) -> w::Ending {
    match value {
        p::Ending::Done => w::Ending::Done,
        p::Ending::Failed => w::Ending::Failed,
        p::Ending::Cancelled { by, at } => {
            w::Ending::Cancelled(w::EndingCancelled { by: encode_party(by, l), at: at.as_nanos() })
        }
        p::Ending::Decided { by, at } => w::Ending::Decided(w::EndingDecided { by: *by, at: at.as_nanos() }),
        p::Ending::Deleted => w::Ending::Deleted,
    }
}
pub(super) fn decode_ending(value: w::Ending) -> p::Ending {
    match value {
        w::Ending::Done => p::Ending::Done,
        w::Ending::Failed => p::Ending::Failed,
        w::Ending::Cancelled(value) => {
            p::Ending::Cancelled { by: decode_party(value.by), at: Wall::from_nanos(value.at) }
        }
        w::Ending::Decided(value) => p::Ending::Decided { by: value.by, at: Wall::from_nanos(value.at) },
        w::Ending::Deleted => p::Ending::Deleted,
    }
}
pub(super) fn encode_lack(value: &p::Lack) -> w::Lack {
    match value {
        p::Lack::Ceiling { holder, dimension, value, asked } => w::Lack::Ceiling(w::LackCeiling {
            holder: encode_ceiling_holder(*holder),
            dimension: encode_ceiling_dimension(*dimension),
            value: *value,
            asked: *asked,
        }),
        p::Lack::HoldOwner { hold, owner } => {
            let owner = match owner {
                p::HoldOwner::Party { person } => w::HoldOwner::Party(w::HoldOwnerParty { person: *person }),
                p::HoldOwner::Task { task } => w::HoldOwner::Task(w::HoldOwnerTask { task: *task }),
            };
            w::Lack::HoldOwner(w::LackHoldOwner { hold: *hold, owner })
        }
        p::Lack::Approver => w::Lack::Approver,
        p::Lack::Budget { needs, left } => w::Lack::Budget(w::LackBudget { needs: *needs, left: *left }),
        p::Lack::Grant { kind } => w::Lack::Grant(w::LackGrant { kind: *kind }),
        p::Lack::Funding => w::Lack::Funding,
        p::Lack::TaskKind { executor } => w::Lack::TaskKind(w::LackTaskKind {
            executor: match executor {
                Some(executor) => Some(encode_executor(*executor)),
                None => None,
            },
        }),
        p::Lack::Depth { most } => w::Lack::Depth(w::LackDepth { most: *most }),
        p::Lack::Deadline => w::Lack::Deadline,
        p::Lack::Tasks { left } => w::Lack::Tasks(w::LackTasks { left: *left }),
        p::Lack::Tool => w::Lack::Tool,
        p::Lack::Scope => w::Lack::Scope,
        p::Lack::Reference => w::Lack::Reference,
        p::Lack::ResourceAccess => w::Lack::ResourceAccess,
        p::Lack::ResourceUnavailable => w::Lack::ResourceUnavailable,
        p::Lack::Shape => w::Lack::Shape,
        p::Lack::Again { required } => w::Lack::Again(w::LackAgain { required: *required }),
        p::Lack::Account => w::Lack::Account,
        p::Lack::Writer => w::Lack::Writer,
        p::Lack::Required { connector, kind } => {
            w::Lack::Required(w::LackRequired { connector: *connector, kind: *kind })
        }
        p::Lack::Failed { connector, kind } => w::Lack::Failed(w::LackFailed { connector: *connector, kind: *kind }),
        p::Lack::Unguarded { connector, kind } => {
            w::Lack::Unguarded(w::LackUnguarded { connector: *connector, kind: *kind })
        }
        p::Lack::Models => w::Lack::Models,
    }
}
pub(super) fn decode_lack(value: w::Lack) -> p::Lack {
    match value {
        w::Lack::HoldOwner(value) => p::Lack::HoldOwner {
            hold: value.hold,
            owner: match value.owner {
                w::HoldOwner::Party(owner) => p::HoldOwner::Party { person: owner.person },
                w::HoldOwner::Task(owner) => p::HoldOwner::Task { task: owner.task },
            },
        },
        w::Lack::Ceiling(row) => p::Lack::Ceiling {
            holder: decode_ceiling_holder(&row.holder),
            dimension: decode_ceiling_dimension(&row.dimension),
            value: row.value,
            asked: row.asked,
        },
        w::Lack::Approver => p::Lack::Approver,
        w::Lack::Budget(value) => p::Lack::Budget { needs: value.needs, left: value.left },
        w::Lack::Grant(value) => p::Lack::Grant { kind: value.kind },
        w::Lack::Funding => p::Lack::Funding,
        w::Lack::TaskKind(value) => match value.executor {
            Some(executor) => p::Lack::TaskKind { executor: Some(decode_executor(executor)) },
            None => p::Lack::TaskKind { executor: None },
        },
        w::Lack::Depth(value) => p::Lack::Depth { most: value.most },
        w::Lack::Deadline => p::Lack::Deadline,
        w::Lack::Tasks(value) => p::Lack::Tasks { left: value.left },
        w::Lack::Tool => p::Lack::Tool,
        w::Lack::Scope => p::Lack::Scope,
        w::Lack::Reference => p::Lack::Reference,
        w::Lack::ResourceAccess => p::Lack::ResourceAccess,
        w::Lack::ResourceUnavailable => p::Lack::ResourceUnavailable,
        w::Lack::Shape => p::Lack::Shape,
        w::Lack::Again(value) => p::Lack::Again { required: value.required },
        w::Lack::Account => p::Lack::Account,
        w::Lack::Writer => p::Lack::Writer,
        w::Lack::Required(value) => p::Lack::Required { connector: value.connector, kind: value.kind },
        w::Lack::Failed(value) => p::Lack::Failed { connector: value.connector, kind: value.kind },
        w::Lack::Unguarded(value) => p::Lack::Unguarded { connector: value.connector, kind: value.kind },
        w::Lack::Models => p::Lack::Models,
    }
}
pub(super) fn encode_limit_kind(value: p::LimitKind, _l: &w::Limits) -> w::LimitKind {
    match value {
        p::LimitKind::SettingsProposals => unreachable!("forge applications cannot propose settings"),
        p::LimitKind::Projects => w::LimitKind::Projects,
        p::LimitKind::PlacedHolds => w::LimitKind::PlacedHolds,
        p::LimitKind::ProjectPlacedHolds => w::LimitKind::ProjectPlacedHolds,
        p::LimitKind::PartyPlacedHolds => w::LimitKind::PartyPlacedHolds,
        p::LimitKind::Exemptions => w::LimitKind::Exemptions,
        p::LimitKind::Words => w::LimitKind::Words,
        p::LimitKind::Identity => w::LimitKind::Identity,
        p::LimitKind::Roles => w::LimitKind::Roles,
        p::LimitKind::Arithmetic => w::LimitKind::Arithmetic,
        p::LimitKind::Duplicate => w::LimitKind::Duplicate,
        p::LimitKind::Empty => w::LimitKind::Empty,
        p::LimitKind::Batch => w::LimitKind::Batch,
        p::LimitKind::ProjectLiveTasks => w::LimitKind::ProjectLiveTasks,
        p::LimitKind::LiveTasks => w::LimitKind::LiveTasks,
        p::LimitKind::Tree => w::LimitKind::Tree,
        p::LimitKind::Depth => w::LimitKind::Depth,
        p::LimitKind::Delegates => w::LimitKind::Delegates,
        p::LimitKind::Subscription => w::LimitKind::Subscription,
        p::LimitKind::Dependencies => w::LimitKind::Dependencies,
        p::LimitKind::Cycle => w::LimitKind::Cycle,
        p::LimitKind::Spec => w::LimitKind::Spec,
        p::LimitKind::Contract => w::LimitKind::Contract,
        p::LimitKind::Authority => w::LimitKind::Authority,
        p::LimitKind::Inputs => w::LimitKind::Inputs,
        p::LimitKind::Attempts => w::LimitKind::Attempts,
        p::LimitKind::LiveDelegates => w::LimitKind::LiveDelegates,
        p::LimitKind::Restore => w::LimitKind::Restore,
        p::LimitKind::Read => w::LimitKind::Read,
        p::LimitKind::Turn => w::LimitKind::Turn,
        p::LimitKind::HoldKind => w::LimitKind::HoldKind,
        p::LimitKind::HoldTaken => w::LimitKind::HoldTaken,
        p::LimitKind::Holds => w::LimitKind::Holds,
        p::LimitKind::InboxFull => w::LimitKind::InboxFull,
        p::LimitKind::Notes => w::LimitKind::Notes,
        p::LimitKind::Revision => w::LimitKind::Revision,
        p::LimitKind::Question => w::LimitKind::Question,
        p::LimitKind::Priority => w::LimitKind::Priority,
        p::LimitKind::Policy => w::LimitKind::Policy,
        p::LimitKind::Resource => w::LimitKind::Resource,
        p::LimitKind::Service => w::LimitKind::Service,
        p::LimitKind::Accounts => w::LimitKind::Accounts,
        p::LimitKind::HolderAccounts => w::LimitKind::HolderAccounts,
        p::LimitKind::Sources => w::LimitKind::Sources,
        p::LimitKind::SignIns => w::LimitKind::SignIns,
        p::LimitKind::Operations => w::LimitKind::Operations,
        p::LimitKind::Grace => w::LimitKind::Grace,
        p::LimitKind::Goals => w::LimitKind::Goals,
    }
}
pub(super) fn decode_limit_kind(value: w::LimitKind) -> p::LimitKind {
    match value {
        w::LimitKind::SettingsProposals => unreachable!("forge applications cannot store a settings proposal limit"),
        w::LimitKind::Projects => p::LimitKind::Projects,
        w::LimitKind::PlacedHolds => p::LimitKind::PlacedHolds,
        w::LimitKind::ProjectPlacedHolds => p::LimitKind::ProjectPlacedHolds,
        w::LimitKind::PartyPlacedHolds => p::LimitKind::PartyPlacedHolds,
        w::LimitKind::Exemptions => p::LimitKind::Exemptions,
        w::LimitKind::Words => p::LimitKind::Words,
        w::LimitKind::Identity => p::LimitKind::Identity,
        w::LimitKind::Roles => p::LimitKind::Roles,
        w::LimitKind::Arithmetic => p::LimitKind::Arithmetic,
        w::LimitKind::Duplicate => p::LimitKind::Duplicate,
        w::LimitKind::Empty => p::LimitKind::Empty,
        w::LimitKind::Batch => p::LimitKind::Batch,
        w::LimitKind::ProjectLiveTasks => p::LimitKind::ProjectLiveTasks,
        w::LimitKind::LiveTasks => p::LimitKind::LiveTasks,
        w::LimitKind::Tree => p::LimitKind::Tree,
        w::LimitKind::Depth => p::LimitKind::Depth,
        w::LimitKind::Delegates => p::LimitKind::Delegates,
        w::LimitKind::Subscription => p::LimitKind::Subscription,
        w::LimitKind::Dependencies => p::LimitKind::Dependencies,
        w::LimitKind::Cycle => p::LimitKind::Cycle,
        w::LimitKind::Spec => p::LimitKind::Spec,
        w::LimitKind::Contract => p::LimitKind::Contract,
        w::LimitKind::Authority => p::LimitKind::Authority,
        w::LimitKind::Inputs => p::LimitKind::Inputs,
        w::LimitKind::Attempts => p::LimitKind::Attempts,
        w::LimitKind::LiveDelegates => p::LimitKind::LiveDelegates,
        w::LimitKind::Restore => p::LimitKind::Restore,
        w::LimitKind::Read => p::LimitKind::Read,
        w::LimitKind::Turn => p::LimitKind::Turn,
        w::LimitKind::HoldKind => p::LimitKind::HoldKind,
        w::LimitKind::HoldTaken => p::LimitKind::HoldTaken,
        w::LimitKind::Holds => p::LimitKind::Holds,
        w::LimitKind::InboxFull => p::LimitKind::InboxFull,
        w::LimitKind::Notes => p::LimitKind::Notes,
        w::LimitKind::Revision => p::LimitKind::Revision,
        w::LimitKind::Question => p::LimitKind::Question,
        w::LimitKind::Priority => p::LimitKind::Priority,
        w::LimitKind::Policy => p::LimitKind::Policy,
        w::LimitKind::Resource => p::LimitKind::Resource,
        w::LimitKind::Service => p::LimitKind::Service,
        w::LimitKind::Accounts => p::LimitKind::Accounts,
        w::LimitKind::HolderAccounts => p::LimitKind::HolderAccounts,
        w::LimitKind::Sources => p::LimitKind::Sources,
        w::LimitKind::SignIns => p::LimitKind::SignIns,
        w::LimitKind::Operations => p::LimitKind::Operations,
        w::LimitKind::Grace => p::LimitKind::Grace,
        w::LimitKind::Goals => p::LimitKind::Goals,
    }
}
#[expect(
    clippy::too_many_lines,
    reason = "one exhaustive translation preserves the complete embedded refusal vocabulary"
)]
pub(super) fn encode_refusal(value: &p::Refusal, l: &w::Limits) -> Result<w::Refusal, w::Problem> {
    Ok(match value {
        p::Refusal::NotRequester { person } => w::Refusal::NotRequester(w::RefusalNotRequester { person: *person }),
        p::Refusal::NotAPerson { party } => w::Refusal::NotAPerson(w::RefusalNotAPerson { party: *party }),
        p::Refusal::Recipe { words } => w::Refusal::Recipe(w::RefusalRecipe { words: words.clone() }),
        p::Refusal::QuestionAnswered { question, by } => w::Refusal::QuestionAnswered(w::RefusalQuestionAnswered {
            question: *question,
            by: match *by {
                p::QuestionAnswerer::Task(value) => w::QuestionAnswerer::Task(w::Number64 { value }),
                p::QuestionAnswerer::Person(value) => w::QuestionAnswerer::Person(w::Number64 { value }),
            },
        }),
        p::Refusal::Unlinked { worker } => w::Refusal::Unlinked(w::RefusalUnlinked { worker: *worker }),
        p::Refusal::Concluded { at } => w::Refusal::Concluded(w::RefusalConcluded { at: at.as_nanos() }),
        p::Refusal::Forgotten { .. } => unreachable!("a restore: settings-store"),
        // Only ChangeSettings emits Stale; forge applications never carry that ask.
        p::Refusal::Stale { .. }
        // Only settings admission emits Full; a forge application carries no settings value.
        | p::Refusal::Full { .. }
        | p::Refusal::Judged { .. }
        // Only an owner's RemoveProject emits LiveTasks; forge requests never carry that ask.
        | p::Refusal::LiveTasks { .. }
        // Only finishing an account sign-in emits SignInRedirect.
        | p::Refusal::SignInRedirect { .. } => {
            return Err(w::Problem { path: w::paths::REFUSAL_TAG, reason: skein_codec::Reason::Bound });
        }
        p::Refusal::NoTerminal => w::Refusal::NoTerminal,
        p::Refusal::LoginUnderWay => w::Refusal::LoginUnderWay,
        p::Refusal::NotLending => w::Refusal::NotLending,
        p::Refusal::NameTaken => w::Refusal::NameTaken,
        p::Refusal::Account { account, why } => w::Refusal::Account(w::RefusalAccount {
                account: *account,
                why: match why {
                    p::AccountWhy::Unknown => w::AccountWhy::Unknown,
                    p::AccountWhy::Provider => w::AccountWhy::Provider,
                    p::AccountWhy::Uses => w::AccountWhy::Uses,
                    p::AccountWhy::Limited => w::AccountWhy::Limited,
                },
            }),
        p::Refusal::NotWellFormed { at, why } => w::Refusal::NotWellFormed(w::RefusalNotWellFormed {
                at: *at,
                why: match why {
                    // Forge application values contain no settings for the core to check.
                    p::Malformed::Settings { .. }
                    // Only a settings change can leave the effective settings unchanged.
                    | p::Malformed::SettingsUnchanged
                    | p::Malformed::Running => {
                        return Err(w::Problem { path: w::paths::MALFORMED_TAG, reason: skein_codec::Reason::Bound });
                    }
                    p::Malformed::ProposedAsAllowed => w::Malformed::ProposedAsAllowed,
                    p::Malformed::Name(rule) => w::Malformed::Name(w::MalformedName {
                            rule: match rule {
                                p::NameRule::Empty => w::NameRule::Empty,
                                p::NameRule::Long => w::NameRule::Long,
                                p::NameRule::Control => w::NameRule::Control,
                                p::NameRule::Space => w::NameRule::Space,
                                p::NameRule::Digits => w::NameRule::Digits,
                                p::NameRule::Character => w::NameRule::Character,
                                p::NameRule::Reserved => w::NameRule::Reserved,
                            },
                        }),
                    p::Malformed::Cycle => w::Malformed::Cycle,
                    p::Malformed::AsAllowedTwice => w::Malformed::AsAllowedTwice,
                    p::Malformed::Conversation => w::Malformed::Conversation,
                    p::Malformed::Cadence => w::Malformed::Cadence,
                    p::Malformed::EndedBy => w::Malformed::EndedBy,
                },
            }),
        p::Refusal::Role { held } => w::Refusal::Role(w::RefusalRole {
                held: match held {
                    Some(value) => Some(encode_role(*value, l)),
                    None => None,
                },
            }),
        p::Refusal::Authority { lacking, proposable } => w::Refusal::Authority(w::RefusalAuthority {
                lacking: encode_lack(lacking),
                proposable: match proposable {
                    None => None,
                    Some(p::Accepter::Nobody) => Some(w::Accepter::Nobody),
                    Some(p::Accepter::Role(role)) => {
                        Some(w::Accepter::Role(w::AccepterRole { role: *role }))
                    }
                },
            }),
        p::Refusal::Limit { which } => {
            w::Refusal::Limit(w::RefusalLimit { which: encode_limit_kind(*which, l) })
        }
        p::Refusal::Moved { now } => {
            w::Refusal::Moved(w::RefusalMoved { now: encode_moved(now, l) })
        }
        p::Refusal::Ended { how } => {
            w::Refusal::Ended(w::RefusalEnded { how: encode_ending(how, l) })
        }
        p::Refusal::Circle { tasks, cut } => w::Refusal::Circle(w::RefusalCircle {
                tasks: numbers(tasks, l.refusal_circle_tasks, w::paths::REFUSAL_CIRCLE_TASKS)?,
                cut: *cut,
            }),
        p::Refusal::Dependency { dependency, how } => w::Refusal::Dependency(w::RefusalDependency {
                dependency: *dependency,
                how: match how {
                    p::DependencyStatus::Done => w::DependencyStatus::Done,
                    p::DependencyStatus::Failed => w::DependencyStatus::Failed,
                    p::DependencyStatus::Cancelled => w::DependencyStatus::Cancelled,
                },
            }),
        p::Refusal::Kept { pending } => w::Refusal::Kept(w::RefusalKept { pending: numbers(pending, l.refusal_kept_pending, w::paths::REFUSAL_KEPT_PENDING)? }),
        p::Refusal::Taken { by } => w::Refusal::Taken(w::RefusalTaken { by: *by }),
        p::Refusal::NoEscalationHolder => w::Refusal::NoEscalationHolder,
        p::Refusal::NotWaiting => w::Refusal::NotWaiting,
        p::Refusal::NoFurther => w::Refusal::NoFurther,
        p::Refusal::Unknown => w::Refusal::Unknown,
        p::Refusal::NotOffered => w::Refusal::NotOffered,
        p::Refusal::ProgramNameReserved => w::Refusal::ProgramNameReserved,
        p::Refusal::Provider => w::Refusal::Provider,
        p::Refusal::KeyConflict => w::Refusal::KeyConflict,
        p::Refusal::Llm { model, why } => {
            w::Refusal::Llm(w::RefusalLlm { model: *model, why: encode_llm_why(*why) })
        }
        p::Refusal::AccountMove { why } => w::Refusal::AccountMove(w::RefusalAccountMove {
                why: match why {
                    p::AccountMoveWhy::NotSignedIn => w::AccountMoveWhy::NotSignedIn,
                    p::AccountMoveWhy::NotOurs => w::AccountMoveWhy::NotOurs,
                    p::AccountMoveWhy::Held => w::AccountMoveWhy::Held,
                    p::AccountMoveWhy::Cancelled => w::AccountMoveWhy::Cancelled,
                    p::AccountMoveWhy::Moving => w::AccountMoveWhy::Moving,
                },
            }),
    })
}
fn decode_question_refusal(value: w::RefusalQuestionAnswered) -> p::Refusal {
    let by = match value.by {
        w::QuestionAnswerer::Task(n) => p::QuestionAnswerer::Task(n.value),
        w::QuestionAnswerer::Person(n) => p::QuestionAnswerer::Person(n.value),
    };
    p::Refusal::QuestionAnswered { question: value.question, by }
}

#[expect(clippy::too_many_lines, reason = "one exhaustive translation of the shared stored refusal vocabulary")]
pub(super) fn decode_refusal(value: w::Refusal) -> p::Refusal {
    match value {
        // Forge application records cannot contain a settings decision's stale revision.
        w::Refusal::QuestionAnswered(v) => decode_question_refusal(v),
        w::Refusal::NotRequester(v) => p::Refusal::NotRequester { person: v.person },
        w::Refusal::NotAPerson(v) => p::Refusal::NotAPerson { party: v.party },
        w::Refusal::Recipe(v) => p::Refusal::Recipe { words: v.words },
        w::Refusal::Unlinked(v) => p::Refusal::Unlinked { worker: v.worker },
        w::Refusal::Concluded(v) => p::Refusal::Concluded { at: Wall::from_nanos(v.at) },
        w::Refusal::Stale(_) => unreachable!("forge applications cannot store a stale settings refusal"),
        w::Refusal::Forgotten(_) => unreachable!("forge applications cannot store a forgotten settings refusal"),
        // Forge application requests never enter settings' held-revision admission.
        w::Refusal::Full(_) => unreachable!("forge applications cannot store a full settings refusal"),
        w::Refusal::Judged(_) => unreachable!("forge applications cannot store a judged settings refusal"),
        w::Refusal::SignInRedirect(_) => unreachable!("forge applications cannot finish an account sign-in"),
        w::Refusal::LiveTasks(_) => unreachable!("forge applications cannot remove projects as an owner"),
        w::Refusal::NoTerminal => p::Refusal::NoTerminal,
        w::Refusal::LoginUnderWay => p::Refusal::LoginUnderWay,
        w::Refusal::NotLending => p::Refusal::NotLending,
        w::Refusal::NameTaken => p::Refusal::NameTaken,
        w::Refusal::Account(value) => p::Refusal::Account {
            account: value.account,
            why: match value.why {
                w::AccountWhy::Unknown => p::AccountWhy::Unknown,
                w::AccountWhy::Provider => p::AccountWhy::Provider,
                w::AccountWhy::Uses => p::AccountWhy::Uses,
                w::AccountWhy::Limited => p::AccountWhy::Limited,
            },
        },
        w::Refusal::NotWellFormed(value) => p::Refusal::NotWellFormed {
            at: value.at,
            why: match value.why {
                // Forge application values contain no settings, in either direction.
                w::Malformed::Settings(_) => unreachable!("forge applications cannot store malformed settings"),
                // An application request cannot be an unchanged settings change.
                w::Malformed::SettingsUnchanged => unreachable!("forge applications cannot store unchanged settings"),
                w::Malformed::Running => unreachable!("forge applications cannot store a settings running choice"),
                w::Malformed::ProposedAsAllowed => p::Malformed::ProposedAsAllowed,
                w::Malformed::Name(value) => p::Malformed::Name(match value.rule {
                    w::NameRule::Empty => p::NameRule::Empty,
                    w::NameRule::Long => p::NameRule::Long,
                    w::NameRule::Control => p::NameRule::Control,
                    w::NameRule::Space => p::NameRule::Space,
                    w::NameRule::Digits => p::NameRule::Digits,
                    w::NameRule::Character => p::NameRule::Character,
                    w::NameRule::Reserved => p::NameRule::Reserved,
                }),
                w::Malformed::Cycle => p::Malformed::Cycle,
                w::Malformed::AsAllowedTwice => p::Malformed::AsAllowedTwice,
                w::Malformed::Conversation => p::Malformed::Conversation,
                w::Malformed::Cadence => p::Malformed::Cadence,
                w::Malformed::EndedBy => p::Malformed::EndedBy,
            },
        },
        w::Refusal::Role(value) => p::Refusal::Role {
            held: match value.held {
                Some(value) => {
                    let result = decode_role(value);
                    Some(result)
                }
                None => None,
            },
        },
        w::Refusal::Authority(value) => p::Refusal::Authority {
            lacking: decode_lack(value.lacking),
            proposable: match value.proposable {
                None => None,
                Some(w::Accepter::Nobody) => Some(p::Accepter::Nobody),
                Some(w::Accepter::Role(role)) => Some(p::Accepter::Role(role.role)),
            },
        },
        w::Refusal::Limit(value) => p::Refusal::Limit { which: decode_limit_kind(value.which) },
        w::Refusal::Moved(value) => p::Refusal::Moved { now: decode_moved(value.now) },
        w::Refusal::Ended(value) => p::Refusal::Ended { how: decode_ending(value.how) },
        w::Refusal::Circle(value) => {
            let w::RefusalCircle { tasks, cut } = value;
            p::Refusal::Circle { tasks: tasks.into_boxed(), cut }
        }
        w::Refusal::Dependency(value) => p::Refusal::Dependency {
            dependency: value.dependency,
            how: match value.how {
                w::DependencyStatus::Done => p::DependencyStatus::Done,
                w::DependencyStatus::Failed => p::DependencyStatus::Failed,
                w::DependencyStatus::Cancelled => p::DependencyStatus::Cancelled,
            },
        },
        w::Refusal::Kept(value) => p::Refusal::Kept { pending: value.pending.into_boxed() },
        w::Refusal::Taken(value) => p::Refusal::Taken { by: value.by },
        w::Refusal::NoEscalationHolder => p::Refusal::NoEscalationHolder,
        w::Refusal::NotWaiting => p::Refusal::NotWaiting,
        w::Refusal::NoFurther => p::Refusal::NoFurther,
        w::Refusal::Unknown => p::Refusal::Unknown,
        w::Refusal::NotOffered => p::Refusal::NotOffered,
        w::Refusal::ProgramNameReserved => p::Refusal::ProgramNameReserved,
        w::Refusal::Provider => p::Refusal::Provider,
        w::Refusal::KeyConflict => p::Refusal::KeyConflict,
        w::Refusal::Llm(value) => {
            let w::RefusalLlm { model, why } = value;
            p::Refusal::Llm { model, why: decode_llm_why(why) }
        }
        w::Refusal::AccountMove(value) => p::Refusal::AccountMove {
            why: match value.why {
                w::AccountMoveWhy::NotSignedIn => p::AccountMoveWhy::NotSignedIn,
                w::AccountMoveWhy::NotOurs => p::AccountMoveWhy::NotOurs,
                w::AccountMoveWhy::Held => p::AccountMoveWhy::Held,
                w::AccountMoveWhy::Cancelled => p::AccountMoveWhy::Cancelled,
                w::AccountMoveWhy::Moving => p::AccountMoveWhy::Moving,
            },
        },
    }
}

fn encode_role(v: p::Role, _l: &w::Limits) -> w::Role {
    match v {
        p::Role::Owner => w::Role::Owner,
        p::Role::Maintainer => w::Role::Maintainer,
        p::Role::Member => w::Role::Member,
        p::Role::Observer => w::Role::Observer,
        p::Role::Policy { role } => w::Role::Policy(w::RolePolicy { role }),
    }
}
fn decode_role(v: w::Role) -> p::Role {
    match v {
        w::Role::Owner => p::Role::Owner,
        w::Role::Maintainer => p::Role::Maintainer,
        w::Role::Member => p::Role::Member,
        w::Role::Observer => p::Role::Observer,
        w::Role::Policy(v) => p::Role::Policy { role: v.role },
    }
}

fn encode_executor(value: p::TaskExecutor) -> w::TaskExecutor {
    match value {
        p::TaskExecutor::Agent { charter } => w::TaskExecutor::Agent(w::TaskExecutorAgent { charter }),
        p::TaskExecutor::Procedure { connector, code } => {
            w::TaskExecutor::Procedure(w::TaskExecutorProcedure { connector, code })
        }
        p::TaskExecutor::Person(address) => {
            w::TaskExecutor::Person(w::TaskExecutorPerson { address: encode_person_address(&address) })
        }
    }
}
fn decode_executor(value: w::TaskExecutor) -> p::TaskExecutor {
    match value {
        w::TaskExecutor::Agent(value) => p::TaskExecutor::Agent { charter: value.charter },
        w::TaskExecutor::Procedure(value) => {
            let w::TaskExecutorProcedure { connector, code } = value;
            p::TaskExecutor::Procedure { connector, code }
        }
        w::TaskExecutor::Person(value) => p::TaskExecutor::Person(decode_person_address(value.address)),
    }
}

fn encode_person_address(value: &p::PersonAddress) -> w::PersonAddress {
    match value {
        p::PersonAddress::Person(value) => w::PersonAddress::Person(w::PersonAddressPerson { value: *value }),
        p::PersonAddress::Role(value) => w::PersonAddress::Role(w::PersonAddressRole { value: *value }),
    }
}
fn decode_person_address(value: w::PersonAddress) -> p::PersonAddress {
    match value {
        w::PersonAddress::Person(value) => {
            let w::PersonAddressPerson { value } = value;
            p::PersonAddress::Person(value)
        }
        w::PersonAddress::Role(value) => {
            let w::PersonAddressRole { value } = value;
            p::PersonAddress::Role(value)
        }
    }
}
fn encode_llm_why(value: p::LlmWhy) -> w::LlmWhy {
    match value {
        p::LlmWhy::Unconfigured => w::LlmWhy::Unconfigured,
        p::LlmWhy::Effort => w::LlmWhy::Effort,
        p::LlmWhy::Charter => w::LlmWhy::Charter,
        p::LlmWhy::Authority => w::LlmWhy::Authority,
        p::LlmWhy::Procedure => w::LlmWhy::Procedure,
        p::LlmWhy::Repeated => w::LlmWhy::Repeated,
        p::LlmWhy::Speed => w::LlmWhy::Speed,
    }
}
fn decode_llm_why(value: w::LlmWhy) -> p::LlmWhy {
    match value {
        w::LlmWhy::Unconfigured => p::LlmWhy::Unconfigured,
        w::LlmWhy::Effort => p::LlmWhy::Effort,
        w::LlmWhy::Charter => p::LlmWhy::Charter,
        w::LlmWhy::Authority => p::LlmWhy::Authority,
        w::LlmWhy::Procedure => p::LlmWhy::Procedure,
        w::LlmWhy::Repeated => p::LlmWhy::Repeated,
        w::LlmWhy::Speed => p::LlmWhy::Speed,
    }
}

fn numbers(values: &[u64], limit: u32, path: w::Path) -> Result<skein_lib::List<u64>, w::Problem> {
    let Ok(length) = u32::try_from(values.len()) else {
        return Err(w::Problem { path, reason: skein_codec::Reason::Bound });
    };
    if length > limit {
        return Err(w::Problem { path, reason: skein_codec::Reason::Bound });
    }
    let mut rows = skein_lib::List::with_capacity(length);
    for value in values {
        rows.push(*value).expect("checked refusal list length");
    }
    Ok(rows)
}

const fn encode_bound(value: p::Bound) -> w::Bound {
    match value {
        p::Bound::Reasoning => w::Bound::Reasoning,
        p::Bound::Metadata => w::Bound::Metadata,
        p::Bound::Items => w::Bound::Items,
        p::Bound::Answer => w::Bound::Answer,
        p::Bound::Tools => w::Bound::Tools,
        p::Bound::HistoryItems => w::Bound::HistoryItems,
        p::Bound::History => w::Bound::History,
        p::Bound::Window => w::Bound::Window,
        p::Bound::Output => w::Bound::Output,
    }
}

const fn decode_bound(value: w::Bound) -> p::Bound {
    match value {
        w::Bound::Reasoning => p::Bound::Reasoning,
        w::Bound::Metadata => p::Bound::Metadata,
        w::Bound::Items => p::Bound::Items,
        w::Bound::Answer => p::Bound::Answer,
        w::Bound::Tools => p::Bound::Tools,
        w::Bound::HistoryItems => p::Bound::HistoryItems,
        w::Bound::History => p::Bound::History,
        w::Bound::Window => p::Bound::Window,
        w::Bound::Output => p::Bound::Output,
    }
}

fn encode_ceiling_holder(value: p::CeilingHolder) -> w::CeilingHolder {
    match value {
        p::CeilingHolder::Rules => w::CeilingHolder::Rules,
        p::CeilingHolder::Policy => w::CeilingHolder::Policy,
        p::CeilingHolder::Role(role) => w::CeilingHolder::Role(w::CeilingRole { role }),
    }
}
fn decode_ceiling_holder(value: &w::CeilingHolder) -> p::CeilingHolder {
    match value {
        w::CeilingHolder::Rules => p::CeilingHolder::Rules,
        w::CeilingHolder::Policy => p::CeilingHolder::Policy,
        w::CeilingHolder::Role(row) => p::CeilingHolder::Role(row.role),
    }
}
fn encode_ceiling_dimension(value: p::CeilingDimension) -> w::CeilingDimension {
    match value {
        p::CeilingDimension::PeriodSpend => w::CeilingDimension::PeriodSpend,
        p::CeilingDimension::Spend => w::CeilingDimension::Spend,
        p::CeilingDimension::Tools => w::CeilingDimension::Tools,
        p::CeilingDimension::Tasks => w::CeilingDimension::Tasks,
        p::CeilingDimension::Depth => w::CeilingDimension::Depth,
        p::CeilingDimension::Executors => w::CeilingDimension::Executors,
        p::CeilingDimension::Grants => w::CeilingDimension::Grants,
        p::CeilingDimension::Deadline => w::CeilingDimension::Deadline,
        p::CeilingDimension::Notes => w::CeilingDimension::Notes,
    }
}
fn decode_ceiling_dimension(value: &w::CeilingDimension) -> p::CeilingDimension {
    match value {
        w::CeilingDimension::PeriodSpend => p::CeilingDimension::PeriodSpend,
        w::CeilingDimension::Spend => p::CeilingDimension::Spend,
        w::CeilingDimension::Tools => p::CeilingDimension::Tools,
        w::CeilingDimension::Tasks => p::CeilingDimension::Tasks,
        w::CeilingDimension::Depth => p::CeilingDimension::Depth,
        w::CeilingDimension::Executors => p::CeilingDimension::Executors,
        w::CeilingDimension::Grants => p::CeilingDimension::Grants,
        w::CeilingDimension::Deadline => p::CeilingDimension::Deadline,
        w::CeilingDimension::Notes => p::CeilingDimension::Notes,
    }
}

#[cfg(test)]
mod settings_boundary_tests {
    use super::*;

    #[test]
    fn a_forge_application_role_refusal_keeps_its_facts() {
        let refusal = p::Refusal::Role { held: None };
        assert_eq!(decode_refusal(encode_refusal(&refusal, &w::CEILINGS).unwrap()), refusal);
    }

    #[test]
    fn the_forge_encoder_explicitly_rejects_settings_refusals() {
        for refusal in [
            p::Refusal::Stale { newest: 2 },
            p::Refusal::Full { revision: 1, tasks: Box::new([]), more: 0 },
            p::Refusal::NotWellFormed {
                at: 0,
                why: p::Malformed::Settings { setting: p::Setting::Rules, fault: p::SettingFault::Shape, detail: None },
            },
            p::Refusal::NotWellFormed { at: 0, why: p::Malformed::SettingsUnchanged },
        ] {
            assert!(encode_refusal(&refusal, &w::CEILINGS).is_err(), "{refusal:?}");
        }
    }
}
