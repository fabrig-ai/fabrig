//! Durable task values translated exhaustively (protocol/store/records.md, 1).
use super::Context;
use crate::generated::tasks as mapped;
use crate::tasks_v13 as wire;
use alloc::boxed::Box;
use jig_domain_core_vocabulary::tasks as domain;
use skein_lib::Wall;

fn result_kind(source: &domain::ResultKind, limits: &wire::Limits) -> Result<wire::ResultKind, wire::Problem> {
    Ok(match source {
        domain::ResultKind::Approved { state, words_present } => {
            wire::ResultKind::Approved(wire::ApprovalMessage { state: state.clone(), words_present: *words_present })
        }
        domain::ResultKind::Job => wire::ResultKind::Job,
        domain::ResultKind::NoChange { .. } => wire::ResultKind::NoChange,
        domain::ResultKind::Report { .. } => wire::ResultKind::Report,
        domain::ResultKind::Verdict { code, fields, .. } => wire::ResultKind::Verdict(wire::VerdictMessage {
            code: *code,
            fields: super::pieces::fields(
                fields,
                limits,
                limits.verdict_message_fields,
                wire::paths::VERDICT_MESSAGE_FIELDS,
            )?,
        }),
        domain::ResultKind::Change { connector, kind, resource, .. } => {
            wire::ResultKind::Change(wire::ChangeMessage { connector: *connector, kind: *kind, resource: *resource })
        }
        domain::ResultKind::Failed => wire::ResultKind::Failed,
        domain::ResultKind::Cancelled => wire::ResultKind::Cancelled,
    })
}
fn read_result_kind(
    source: wire::ResultKind,
    raised: Box<[u8]>,
    limits: &wire::Limits,
) -> Result<domain::ResultKind, wire::Problem> {
    let result = match source {
        wire::ResultKind::Approved(source) => {
            let wire::ApprovalMessage { state, words_present } = source;
            domain::ResultKind::Approved { state, words_present }
        }
        wire::ResultKind::Job => domain::ResultKind::Job,
        wire::ResultKind::NoChange => return Ok(domain::ResultKind::NoChange { raised }),
        wire::ResultKind::Report => return Ok(domain::ResultKind::Report { raised }),
        wire::ResultKind::Verdict(source) => {
            let wire::VerdictMessage { code, fields } = source;
            return Ok(domain::ResultKind::Verdict {
                code,
                fields: super::pieces::read_fields(fields, limits, wire::paths::VERDICT_MESSAGE_FIELDS)?,
                raised,
            });
        }
        wire::ResultKind::Change(source) => {
            let wire::ChangeMessage { connector, kind, resource } = source;
            return Ok(domain::ResultKind::Change { connector, kind, resource, raised });
        }
        wire::ResultKind::Failed => domain::ResultKind::Failed,
        wire::ResultKind::Cancelled => domain::ResultKind::Cancelled,
    };
    if raised.is_empty() {
        Ok(result)
    } else {
        Err(wire::paths::RESULT_MESSAGE_RAISED.problem(skein_codec::Reason::Malformed))
    }
}

/// Translate `MessageKind` to its durable value.
pub fn message_kind(source: &domain::MessageKind, limits: &wire::Limits) -> Result<wire::MessageKind, wire::Problem> {
    message_kind_to_record(source, &mut Context::new(limits, None))
}
/// Read `MessageKind` from its durable value.
pub fn read_message_kind(
    source: wire::MessageKind,
    limits: &wire::Limits,
) -> Result<domain::MessageKind, wire::Problem> {
    message_kind_to_domain(source, &mut Context::new(limits, None))
}

// A connector offer lives on its holding, not in an inbox or an activity row.
pub fn message_kind_to_record(
    source: &domain::MessageKind,
    context: &mut Context<'_>,
) -> Result<wire::MessageKind, wire::Problem> {
    word_kind_to_record(source, false, context)
}

pub(super) fn word_kind_to_record(
    source: &domain::MessageKind,
    forced: bool,
    context: &mut Context<'_>,
) -> Result<wire::MessageKind, wire::Problem> {
    use domain::MessageKind as D;
    use wire::MessageKind as W;
    Ok(match *source {
        D::Escalation { task, revision } => W::Escalation(wire::EscalationMessage { task, revision }),
        D::Proposal { proposer, proposal, kind } => {
            W::Proposal(wire::ProposalMessage { proposer, proposal, kind: mapped::proposal_kind_to_record(&kind) })
        }
        D::PersonStalled { task } => W::PersonStalled(wire::StalledMessage { task }),
        D::ProposalDecision { proposal, accepted } => W::ProposalDecision(wire::DecisionMessage { proposal, accepted }),
        D::Words => W::Words,
        D::EffectNotMade { entry } => W::EffectNotMade(wire::EffectMessage { entry }),
        D::Amendment { revision } => W::Amendment(wire::AmendmentMessage { revision }),
        D::Question => W::Question,
        D::Answer { question } => W::Answer(wire::AnswerMessage { question }),
        D::Notice { subscription, target, state } => {
            W::Notice(wire::NoticeMessage { subscription, target, state: mapped::notice_state_to_record(&state) })
        }
        D::Cadence { turn } => W::Cadence(wire::CadenceMessage { turn: turn.as_nanos() }),
        D::Timer { subscription } => W::Timer(wire::TimerMessage { subscription }),
        D::News { subscription, class } => {
            W::News(wire::NewsMessage { subscription, class: mapped::news_class_to_record(&class) })
        }
        D::Result(ref result) => W::Result(wire::ResultMessage {
            kind: result_kind(result, context.limits)?,
            forced,
            raised: result.raised().into(),
        }),
        D::Met { dependency, removed } => W::Met(wire::MetMessage { dependency, removed }),
        D::FinishRequested { revision } => W::FinishRequested(wire::AmendmentMessage { revision }),
        D::SettingsDecision { proposal, outcome } => W::SettingsDecision(wire::SettingsDecisionMessage {
            proposal,
            outcome: mapped::settings_outcome_to_record(&outcome),
        }),
        D::QuestionEnded { question } => W::QuestionEnded(wire::AnswerMessage { question }),
        D::QuestionAnswered { question } => W::QuestionAnswered(wire::AnswerMessage { question }),
        D::QuestionOwed => W::QuestionOwed,
        D::NothingAwaited => W::NothingAwaited,
        D::PassedQuestion { question } => W::PassedQuestion(wire::AnswerMessage { question }),
        D::PassedAnswer { question } => W::PassedAnswer(wire::AnswerMessage { question }),
        D::DeferralMet { question } => W::DeferralMet(wire::AnswerMessage { question }),
        D::QuestionReminder { question } => W::QuestionReminder(wire::AnswerMessage { question }),
        D::Holding | D::HoldingReminder | D::HoldingMet => {
            return Err(wire::paths::WORD_KIND.problem(skein_codec::Reason::Tag));
        }
    })
}

pub fn message_kind_to_domain(
    source: wire::MessageKind,
    context: &mut Context<'_>,
) -> Result<domain::MessageKind, wire::Problem> {
    let (kind, _) = word_kind_to_domain(source, context)?;
    Ok(kind)
}

pub(super) fn word_kind_to_domain(
    source: wire::MessageKind,
    context: &mut Context<'_>,
) -> Result<(domain::MessageKind, bool), wire::Problem> {
    use domain::MessageKind as D;
    use wire::MessageKind as W;
    let kind = match source {
        W::Escalation(wire::EscalationMessage { task, revision }) => D::Escalation { task, revision },
        W::Proposal(wire::ProposalMessage { proposer, proposal, kind }) => {
            D::Proposal { proposer, proposal, kind: mapped::proposal_kind_to_domain(kind) }
        }
        W::PersonStalled(wire::StalledMessage { task }) => D::PersonStalled { task },
        W::ProposalDecision(wire::DecisionMessage { proposal, accepted }) => D::ProposalDecision { proposal, accepted },
        W::Words => D::Words,
        W::EffectNotMade(wire::EffectMessage { entry }) => D::EffectNotMade { entry },
        W::Amendment(wire::AmendmentMessage { revision }) => D::Amendment { revision },
        W::Question => D::Question,
        W::Answer(wire::AnswerMessage { question }) => D::Answer { question },
        W::Notice(wire::NoticeMessage { subscription, target, state }) => {
            D::Notice { subscription, target, state: mapped::notice_state_to_domain(state) }
        }
        W::Cadence(wire::CadenceMessage { turn }) => D::Cadence { turn: Wall::from_nanos(turn) },
        W::Timer(wire::TimerMessage { subscription }) => D::Timer { subscription },
        W::News(wire::NewsMessage { subscription, class }) => {
            D::News { subscription, class: mapped::news_class_to_domain(class) }
        }
        W::Result(wire::ResultMessage { kind, forced, raised }) => {
            return Ok((D::Result(read_result_kind(kind, raised, context.limits)?), forced));
        }
        W::Met(wire::MetMessage { dependency, removed }) => D::Met { dependency, removed },
        W::FinishRequested(wire::AmendmentMessage { revision }) => D::FinishRequested { revision },
        W::SettingsDecision(wire::SettingsDecisionMessage { proposal, outcome }) => {
            D::SettingsDecision { proposal, outcome: mapped::settings_outcome_to_domain(outcome) }
        }
        W::QuestionEnded(wire::AnswerMessage { question }) => D::QuestionEnded { question },
        W::QuestionAnswered(wire::AnswerMessage { question }) => D::QuestionAnswered { question },
        W::QuestionOwed => D::QuestionOwed,
        W::NothingAwaited => D::NothingAwaited,
        W::PassedQuestion(wire::AnswerMessage { question }) => D::PassedQuestion { question },
        W::PassedAnswer(wire::AnswerMessage { question }) => D::PassedAnswer { question },
        W::DeferralMet(wire::AnswerMessage { question }) => D::DeferralMet { question },
        W::QuestionReminder(wire::AnswerMessage { question }) => D::QuestionReminder { question },
    };
    Ok((kind, false))
}
