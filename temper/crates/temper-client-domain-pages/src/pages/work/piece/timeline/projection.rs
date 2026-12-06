//! Public sentence facts, without wording or diagnostic payloads (client/pages/piece.md, 4).

use super::stream::{Event, Fact};
use super::{Context, End, Ending, Kind, Landing, Outcome, Title};
use crate::Address;
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_lib::{List, Map, Wall};
use temper_client_domain_forge::{forge::findings::RedEventKind, readout};
use temper_client_protocol_wire::v1 as w;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Operation {
    task: u64,
    round: u16,
    head: Option<[u8; 32]>,
    step: CheckStep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum CheckStep {
    Formed,
    Probe,
    Proved,
}

pub(super) enum Projected {
    Skip,
    Line(Kind),
    Start(Title),
    End { kind: Kind, state: Ending, commit: Option<[u8; 7]> },
    Check { operation: Operation, kind: Kind },
}

pub(super) fn line(event: Event, context: &Context, outcomes: &Map<u64, Outcome>) -> Projected {
    let task = event.key.task;
    match event.fact {
        Fact::Jig(event) => jig_line(event, context, outcomes),
        Fact::Forge(event) => forge(event, context),
        Fact::Red(event) => {
            let piece = Some(context.head.title.clone());
            Projected::Line(match event {
                RedEventKind::Filed { tests } => Kind::RedFiled { piece, tests },
                RedEventKind::Cleared => Kind::RedCleared { piece },
            })
        }
        Fact::Fallback(end) => {
            if let Ending::Done | Ending::Landed | Ending::Ended | Ending::SetAside = end.state
                && outcomes.contains_key(&task)
            {
                return Projected::Skip;
            }
            let part = part(context, task);
            ending(part, end.state, false, None, end.commit)
        }
    }
}

fn part(context: &Context, task: u64) -> Option<Title> {
    if task == context.task {
        return None;
    }
    Some(context.direct.get(&task)?.title.clone())
}

fn title(task: c::TimelineTask, context: &Context) -> Title {
    let known = match context.subject(task.task) {
        Some(subject) => Some(&subject.title),
        None => context.trail.get(&task.task),
    };
    if let Some(known) = known {
        let title = if task.title.is_empty() { known.title.clone() } else { task.title };
        return Title { title, address: known.address.clone() };
    }
    Title { title: task.title, address: None }
}

fn actor_title(actor: c::Actor, context: &Context) -> Option<Title> {
    match actor {
        c::Actor::Task(task) => match context.subject(task) {
            Some(subject) => Some(subject.title.clone()),
            None => context.trail.get(&task).cloned(),
        },
        c::Actor::Party(_) | c::Actor::Deployment | c::Actor::ProjectDeployment { .. } => None,
    }
}

fn yours(party: Option<u64>, actor: Option<c::Actor>) -> bool {
    if let (Some(party), Some(c::Actor::Party(person))) = (party, actor) { party == person } else { false }
}

fn ending(
    part: Option<Title>,
    state: Ending,
    by_you: bool,
    branch: Option<Box<[u8]>>,
    commit: Option<[u8; 7]>,
) -> Projected {
    Projected::End { kind: Kind::Ended { part, state, by_you, branch }, state, commit }
}

fn jig_line(event: c::TimelineEvent, context: &Context, outcomes: &Map<u64, Outcome>) -> Projected {
    let task = event.task.task;
    let own = task == context.task;
    let kind = match event.kind {
        c::TimelineKind::Made { actor, requester: _, source } => {
            let by_you = yours(context.party, actor);
            if let Some(chat) = source
                && chat.task != 0
                && !chat.title.is_empty()
            {
                // Jig only supplies the conversation after checking its owner and visibility.
                Kind::Started {
                    by_you,
                    chat: Some(Title { title: chat.title, address: Some(Address::Chat { task: chat.task }) }),
                }
            } else if let Some(author @ c::Actor::Task(_)) = actor {
                Kind::PlannedBy { requester: actor_title(author, context) }
            } else {
                Kind::Started { by_you, chat: None }
            }
        }
        c::TimelineKind::Delegated { first, members } => {
            let count = u32::try_from(members.len()).expect("bounded delegation batch");
            if count == 0 {
                return Projected::Skip;
            }
            let titles = if first && !(2..=3).contains(&count) {
                List::with_capacity(0)
            } else {
                let mut titles = List::with_capacity(count);
                for member in members {
                    if member.task != 0 && member.task != task {
                        titles.push(title(member, context)).expect("subset of the batch titles");
                    }
                }
                titles
            };
            if first { Kind::PartsPlanned { count, titles } } else { Kind::PartsAdded { parts: titles } }
        }
        c::TimelineKind::FirstStart => {
            if !own {
                return Projected::Start(title(event.task, context));
            }
            Kind::PlanningStarted
        }
        c::TimelineKind::Ended { ending: ended } => {
            if ended == c::TimelineEnding::Done && outcomes.contains_key(&task) {
                return Projected::Skip;
            }
            let old = match context.subject(task) {
                Some(subject) => subject.end,
                None => None,
            };
            let (state, by_you, commit) = match ended {
                c::TimelineEnding::Done => match old {
                    Some(End { state: Ending::Landed, commit, .. }) => (Ending::Landed, false, commit),
                    Some(_) | None => (Ending::Done, false, None),
                },
                c::TimelineEnding::Failed => (Ending::Failed, false, None),
                c::TimelineEnding::Cancelled { by } => (Ending::Closed, yours(context.party, Some(by)), None),
            };
            let part = if own { None } else { Some(title(event.task, context)) };
            return ending(part, state, by_you, None, commit);
        }
        c::TimelineKind::Words { sender, snippet } => {
            let by_you = context.party == Some(sender);
            Kind::Words { by_you, snippet: if by_you { snippet } else { None } }
        }
        c::TimelineKind::Amended { actor } => {
            Kind::Amended { by_you: yours(context.party, Some(actor)), by: actor_title(actor, context) }
        }
        c::TimelineKind::Held { actor, why } => Kind::Held { by_you: yours(context.party, actor), why },
        c::TimelineKind::Released { actor } => Kind::Released { by_you: yours(context.party, Some(actor)) },
        c::TimelineKind::NeedAsked { question, .. } => {
            let asker = if own { None } else { Some(title(event.task, context)) };
            Kind::NeedAsked { asker, question }
        }
        c::TimelineKind::NeedAnswered { actor, choice, .. } => {
            Kind::NeedAnswered { by_you: yours(context.party, Some(actor)), choice }
        }
    };
    Projected::Line(kind)
}

fn branch(event: &w::HistoryEvent) -> Option<Box<[u8]>> {
    let destination = event.destination.as_ref()?;
    if destination.branch.is_empty() {
        return None;
    }
    Some(destination.branch.clone())
}

fn commit(event: &w::HistoryEvent, context: &Context) -> Option<[u8; 7]> {
    if let Some(head) = &event.head {
        return readout::hex(head).first_chunk().copied();
    }
    context.subject(event.change)?.end?.commit
}

pub(super) fn outcome(event: &Event, context: &Context) -> Option<Outcome> {
    let Fact::Forge(event) = &event.fact else { return None };
    let at = Wall::from_nanos(event.at);
    if let w::HistoryWhat::Landed = event.what {
        let landing = Landing {
            branch: branch(event),
            landing_branch: match &event.destination {
                Some(destination) => destination.landing_branch,
                None => None,
            },
            commit: commit(event, context),
        };
        Some(Outcome::Landed { at, landing })
    } else if let w::HistoryWhat::Ended(w::HistoryEnded { ending: w::HistoryEnding::NoChange }) = event.what {
        Some(Outcome::SetAside { at })
    } else {
        None
    }
}

pub(super) fn forge_line(what: &w::HistoryWhat, own: bool) -> bool {
    match what {
        w::HistoryWhat::Landed | w::HistoryWhat::Ended(w::HistoryEnded { ending: w::HistoryEnding::NoChange }) => true,
        w::HistoryWhat::Ready
        | w::HistoryWhat::Conflict(_)
        | w::HistoryWhat::Settled(_)
        | w::HistoryWhat::Formed(_)
        | w::HistoryWhat::Probe
        | w::HistoryWhat::Proved(_)
        | w::HistoryWhat::Answered(w::HistoryAnswered {
            ask: w::HistoryAsk::Resolution,
            outcome: w::HistoryDelegateOutcome::Pushed,
        }) => own,
        w::HistoryWhat::Unready(_)
        | w::HistoryWhat::Joined(_)
        | w::HistoryWhat::Departed(_)
        | w::HistoryWhat::Selected
        | w::HistoryWhat::Update(_)
        | w::HistoryWhat::Updated(_)
        | w::HistoryWhat::Job(_)
        | w::HistoryWhat::JobEnded(_)
        | w::HistoryWhat::Asked(_)
        | w::HistoryWhat::Answered(_)
        | w::HistoryWhat::Pushed
        | w::HistoryWhat::Delivered(_)
        | w::HistoryWhat::Paused(_)
        | w::HistoryWhat::Resumed
        | w::HistoryWhat::RoundEnded(_)
        | w::HistoryWhat::Gate(_)
        | w::HistoryWhat::GateEnded(_)
        | w::HistoryWhat::Search
        | w::HistoryWhat::Searched(_)
        | w::HistoryWhat::ProbeEnded(_)
        | w::HistoryWhat::Turn(_)
        | w::HistoryWhat::Recorded(_)
        | w::HistoryWhat::Ended(_)
        | w::HistoryWhat::LandingEnded(_)
        | w::HistoryWhat::Held(_)
        | w::HistoryWhat::Released(_)
        | w::HistoryWhat::After(_) => false,
    }
}

fn forge(event: w::HistoryEvent, context: &Context) -> Projected {
    let part = part(context, event.change);
    let kind = match &event.what {
        w::HistoryWhat::Ready => Kind::Ready { part },
        w::HistoryWhat::Conflict(conflict) => {
            Kind::Conflict { part, branch: branch(&event), earlier: conflict.with == w::HistoryWith::Earlier }
        }
        w::HistoryWhat::Settled(settled) => {
            Kind::Resolved { part, branch: branch(&event), earlier: settled.with == w::HistoryWith::Earlier }
        }
        w::HistoryWhat::Answered(w::HistoryAnswered {
            ask: w::HistoryAsk::Resolution,
            outcome: w::HistoryDelegateOutcome::Pushed,
        }) => Kind::Resolved { part, branch: branch(&event), earlier: false },
        w::HistoryWhat::Formed(_) => return check(&event, CheckStep::Formed, Kind::ChecksStarted { part }),
        w::HistoryWhat::Probe => return check(&event, CheckStep::Probe, Kind::ChecksStarted { part }),
        w::HistoryWhat::Proved(_) => return check(&event, CheckStep::Proved, Kind::ChecksPassed { part }),
        w::HistoryWhat::Landed => {
            return ending(part, Ending::Landed, false, branch(&event), commit(&event, context));
        }
        w::HistoryWhat::Ended(w::HistoryEnded { ending: w::HistoryEnding::NoChange }) => {
            return ending(part, Ending::SetAside, false, None, None);
        }
        w::HistoryWhat::Unready(_)
        | w::HistoryWhat::Joined(_)
        | w::HistoryWhat::Departed(_)
        | w::HistoryWhat::Selected
        | w::HistoryWhat::Update(_)
        | w::HistoryWhat::Updated(_)
        | w::HistoryWhat::Job(_)
        | w::HistoryWhat::JobEnded(_)
        | w::HistoryWhat::Asked(_)
        | w::HistoryWhat::Answered(_)
        | w::HistoryWhat::Pushed
        | w::HistoryWhat::Delivered(_)
        | w::HistoryWhat::Paused(_)
        | w::HistoryWhat::Resumed
        | w::HistoryWhat::RoundEnded(_)
        | w::HistoryWhat::Gate(_)
        | w::HistoryWhat::GateEnded(_)
        | w::HistoryWhat::Search
        | w::HistoryWhat::Searched(_)
        | w::HistoryWhat::ProbeEnded(_)
        | w::HistoryWhat::Turn(_)
        | w::HistoryWhat::Recorded(_)
        | w::HistoryWhat::Ended(_)
        | w::HistoryWhat::LandingEnded(_)
        | w::HistoryWhat::Held(_)
        | w::HistoryWhat::Released(_)
        | w::HistoryWhat::After(_) => return Projected::Skip,
    };
    Projected::Line(kind)
}

fn check(event: &w::HistoryEvent, step: CheckStep, kind: Kind) -> Projected {
    let Some(landing) = &event.landing else { return Projected::Skip };
    let operation = Operation { task: landing.task, round: landing.round, head: event.head, step };
    Projected::Check { operation, kind }
}
