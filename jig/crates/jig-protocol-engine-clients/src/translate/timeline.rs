//! Public history over the Jig wire (jig/docs/design/domain/tasks/history.md, 3).
use super::w;
use crate::generated::client as mapped;
use alloc::boxed::Box;
use jig_domain_core_vocabulary::{
    reads::{TimelinePage, TimelinePosition},
    tasks::{
        Newest, Party, ProposalKind,
        timeline::{
            NeedIdentity, NeedObject, NeedQuestion, NeedText, PersonForm, TimelineEnding, TimelineKind, TimelineTask,
        },
    },
};
use skein_lib::{List, Reader, Writer, length::len_u64};

// A distinct cursor form, without changing any existing query's cursor layout.
const TAG: &[u8] = b"JigTimeline\x01";
const SIZE: usize = TAG.len() + 7 * 8;

pub(super) fn position(value: w::Cursor) -> Option<TimelinePosition> {
    if value.value.len() != SIZE {
        return None;
    }
    let mut reader = Reader::new(&value.value);
    if reader.bytes(u32::try_from(TAG.len()).expect("fixed prefix width"))? != TAG {
        return None;
    }
    Some(TimelinePosition {
        party: reader.u64()?,
        task: reader.u64()?,
        snapshot: reader.u64()?,
        epoch: reader.u64()?,
        at: Newest::from_raw(reader.u64()?),
        source: reader.u64()?,
        number: reader.u64()?,
    })
}

fn cursor(value: TimelinePosition, limits: &w::Limits) -> Result<w::Cursor, w::Problem> {
    if len_u64(SIZE) > u64::from(limits.cursor_value) {
        return Err(w::paths::CURSOR_VALUE.problem(skein_codec::Reason::Bound));
    }
    let mut writer = Writer::new(SIZE);
    writer.put(TAG).expect("fixed prefix");
    for number in [value.party, value.task, value.snapshot, value.epoch, value.at.raw(), value.source, value.number] {
        writer.put(&number.to_be_bytes()).expect("fixed position");
    }
    Ok(w::Cursor { value: writer.finish() })
}

pub(super) fn page(value: &TimelinePage, limits: &w::Limits) -> Result<w::ReadValue, w::Problem> {
    let mut events = List::with_capacity(value.events.len().min(limits.timeline_page_events));
    for event in &value.events {
        events
            .push(w::TimelineEvent {
                number: event.number,
                at: event.at.as_nanos(),
                task: task(&event.task),
                kind: kind(event.task.task, &event.kind),
            })
            .or(Err(w::paths::TIMELINE_PAGE_EVENTS.problem(skein_codec::Reason::Bound)))?;
    }
    let next = match value.next {
        Some(next) => Some(cursor(next, limits)?),
        None => None,
    };
    Ok(w::ReadValue::Timeline(Box::new(w::TimelinePage { events, next })))
}

fn task(value: &TimelineTask) -> w::TimelineTask {
    w::TimelineTask { task: value.task, title: value.title.clone() }
}

fn actor(value: Party) -> w::Actor {
    match value {
        Party::Person(value) => w::Actor::Party(w::ActorParty { value }),
        Party::Task(value) => w::Actor::Task(w::ActorTask { value }),
        Party::Deployment { project } => w::Actor::ProjectDeployment(w::ActorProjectDeployment { project }),
    }
}

fn optional_actor(value: Option<Party>) -> Option<w::Actor> {
    match value {
        Some(value) => Some(actor(value)),
        None => None,
    }
}

fn kind(asker: u64, value: &TimelineKind) -> w::TimelineKind {
    match value {
        TimelineKind::Made { actor: by, requester, source } => w::TimelineKind::Made(w::TimelineMade {
            actor: optional_actor(*by),
            requester: optional_actor(*requester),
            source: match source {
                Some(from) => Some(task(&from.task)),
                None => None,
            },
        }),
        TimelineKind::Delegated { first, members } => {
            let mut rows = List::with_capacity(u32::try_from(members.len()).expect("admitted batch count"));
            for member in members {
                rows.push(task(member)).expect("measured members");
            }
            w::TimelineKind::Delegated(w::TimelineDelegated { first: *first, members: rows })
        }
        TimelineKind::FirstStart => w::TimelineKind::FirstStart,
        TimelineKind::Ended { ending } => w::TimelineKind::Ended(w::TimelineEnded {
            ending: match ending {
                TimelineEnding::Done => w::TimelineEnding::Done,
                TimelineEnding::Failed => w::TimelineEnding::Failed,
                TimelineEnding::Cancelled { by } => {
                    w::TimelineEnding::Cancelled(w::TimelineCancelled { by: actor(*by) })
                }
            },
        }),
        TimelineKind::Words { sender, snippet } => {
            w::TimelineKind::Words(w::TimelineWords { sender: *sender, snippet: snippet.clone() })
        }
        TimelineKind::Amended { actor: by } => w::TimelineKind::Amended(w::TimelineActor { actor: actor(*by) }),
        TimelineKind::Held { actor: by, why } => w::TimelineKind::Held(w::TimelineHeld {
            actor: optional_actor(*by),
            why: mapped::hold_category_to_record(why),
        }),
        TimelineKind::Released { actor: by } => w::TimelineKind::Released(w::TimelineActor { actor: actor(*by) }),
        TimelineKind::NeedAsked { need, question, .. } => w::TimelineKind::NeedAsked(w::TimelineNeedAsked {
            need: need_key(asker, *need),
            question: question_facts(question),
        }),
        TimelineKind::NeedAnswered { need, actor: by, choice, .. } => {
            w::TimelineKind::NeedAnswered(w::TimelineNeedAnswered {
                need: need_key(asker, *need),
                actor: actor(*by),
                choice: choice.clone(),
            })
        }
    }
}

fn need_key(asker: u64, need: NeedIdentity) -> w::TimelineNeedKey {
    let object = match need.object {
        NeedObject::Question { message } => w::InboxObject::Question(w::InboxObjectQuestion { message }),
        NeedObject::PersonTask => w::InboxObject::PersonTask,
        NeedObject::Proposal { number } => w::InboxObject::Proposal(w::InboxObjectProposal {
            proposer: w::Proposer::Task(w::ProposerTask { value: asker }),
            number,
        }),
        NeedObject::Escalation { revision } => w::InboxObject::Escalation(w::InboxObjectEscalation { revision }),
    };
    w::TimelineNeedKey { task: need.task, object }
}

fn text(value: &NeedText) -> w::DocumentText {
    w::DocumentText { bytes: value.bytes.clone(), cut: value.cut }
}

fn question_facts(value: &NeedQuestion) -> w::TimelineQuestion {
    match value {
        NeedQuestion::Question { words } => {
            w::TimelineQuestion::Question(w::TimelineQuestionWords { words: text(words) })
        }
        NeedQuestion::PersonTask { words, form } => w::TimelineQuestion::PersonTask(w::TimelineQuestionPersonTask {
            words: text(words),
            form: match form {
                PersonForm::Words => w::TimelinePersonForm::Words,
                PersonForm::Choice => w::TimelinePersonForm::Choice,
                PersonForm::Approval => w::TimelinePersonForm::Approval,
            },
        }),
        NeedQuestion::Proposal { reason, kind } => w::TimelineQuestion::Proposal(w::TimelineQuestionProposal {
            reason: text(reason),
            kind: match kind {
                ProposalKind::Batch => w::MessageProposalKind::Batch,
                ProposalKind::Effect => w::MessageProposalKind::Effect,
                ProposalKind::Amend => w::MessageProposalKind::Amend,
                ProposalKind::Widen => w::MessageProposalKind::Widen,
                ProposalKind::Release => w::MessageProposalKind::Release,
                ProposalKind::Settings => w::MessageProposalKind::Settings,
            },
        }),
        NeedQuestion::Escalation { why } => {
            w::TimelineQuestion::Escalation(w::TimelineQuestionEscalation { why: mapped::hold_category_to_record(why) })
        }
    }
}
