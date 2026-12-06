//! The wire's starts, moves and ways (temper/docs/design/domain/ways/README.md, 11).
use alloc::boxed::Box;
use jig_domain_core::tasks::TemplateBudget;
use skein_lib::{List, Wall};
use temper_client_protocol_wire::v1::{self as w, Record};
use temper_engine_domain as root;
use temper_engine_domain::ways::WorkDeadline;
use temper_engine_domain_forge as forge;

fn budget(value: Option<w::WorkBudget>) -> Option<TemplateBudget> {
    match value {
        Some(w::WorkBudget::Amount(value)) => Some(TemplateBudget::Amount(value.amount)),
        Some(w::WorkBudget::AsAllowed(value)) => Some(TemplateBudget::AsAllowed { cap: value.cap }),
        None => None,
    }
}

fn deadline(value: Option<w::WorkDeadline>) -> Option<WorkDeadline> {
    match value {
        Some(w::WorkDeadline::Named) => Some(WorkDeadline::Named),
        Some(w::WorkDeadline::Span(value)) => Some(WorkDeadline::Span(value.span)),
        Some(w::WorkDeadline::At(value)) => Some(WorkDeadline::At(Wall::from_nanos(value.at))),
        Some(w::WorkDeadline::None) => Some(WorkDeadline::None),
        None => None,
    }
}

fn llm(value: Option<w::WorkLlm>) -> Option<root::WorkLlm> {
    match value {
        Some(value) => {
            Some(root::WorkLlm { model: value.model, effort: value.effort, speed: value.speed, account: value.account })
        }
        None => None,
    }
}

pub(super) fn chat(value: w::StartChat) -> root::StartChat {
    root::StartChat {
        project: value.project,
        words: value.words,
        budget: budget(value.budget),
        deadline: deadline(value.deadline),
        after: value.after.into_boxed(),
        llm: llm(value.llm),
    }
}

pub(super) fn start(value: w::StartWork) -> root::StartWork {
    let approvals = match value.approvals {
        Some(approvals) => {
            let mut out = List::with_capacity(approvals.len());
            for approval in &approvals {
                let freshness = match approval.freshness {
                    w::WorkFreshness::Exact => root::WorkFreshness::Exact,
                    w::WorkFreshness::Clean => root::WorkFreshness::Clean,
                };
                out.push(root::WorkApproval { role: approval.role, people: approval.people, freshness })
                    .expect("one approval per admitted value");
            }
            Some(out.into_boxed())
        }
        None => None,
    };
    root::StartWork {
        project: value.project,
        way: value.way,
        words: value.words,
        repository: match value.repository {
            Some(repository) => Some(forge::DraftRepository { owner: repository.owner, name: repository.name }),
            None => None,
        },
        into: value.into,
        from: match value.from {
            Some(from) => Some(root::ways::work::WorkFrom { branch: from.branch, at: from.at }),
            None => None,
        },
        after: value.after.into_boxed(),
        values: root::ways::WorkValues {
            budget: budget(value.budget),
            deadline: deadline(value.deadline),
            priority: value.priority,
            llm: None,
            ci: value.ci,
            up_to_date: value.up_to_date,
            approvals,
        },
        llm: llm(value.llm),
    }
}

pub(super) fn answer(value: forge::WorkOutcome, limits: &w::Limits) -> Option<w::Outcome> {
    Some(match value {
        forge::WorkOutcome::Started { task, way, source, ignored } => {
            let mut lines = List::with_capacity(limits.started_ignored);
            for line in ignored {
                lines.push(line).ok()?;
            }
            w::Outcome::Started(w::Started { task, way, source, ignored: lines })
        }
        forge::WorkOutcome::Refused { words } => w::Outcome::WorkRefused(w::WorkRefused { words }),
        forge::WorkOutcome::Unread => w::Outcome::Unread,
        forge::WorkOutcome::Moved { revision } => w::Outcome::WorkMoved(w::WorkMoved { revision }),
    })
}

pub(super) fn ways(value: root::WorkWays, limits: &w::Limits) -> Option<Box<[u8]>> {
    let state = match value.state {
        root::WorkWaysState::Own { revision, source } => w::WaysState::Own(w::OwnWays { revision, source }),
        root::WorkWaysState::Stock => w::WaysState::Stock,
        root::WorkWaysState::Unread => w::WaysState::Unread,
    };
    let mut offered = List::with_capacity(limits.ways_offered);
    for row in value.offered {
        let mut takes = List::with_capacity(limits.offered_way_takes);
        for take in &row.takes {
            takes.push(super::maps::exit_take_to_record(take)).ok()?;
        }
        offered
            .push(w::OfferedWay {
                name: row.name,
                start: row.start,
                inputs: List::from_boxed(row.inputs),
                takes,
                headline: row.headline,
                line: row.line,
                default: row.default,
                ignored: List::from_boxed(row.ignored),
            })
            .ok()?;
    }
    w::Ways { state, refused: value.refused, offered, ignored: List::from_boxed(value.ignored) }.encode(limits).ok()
}
