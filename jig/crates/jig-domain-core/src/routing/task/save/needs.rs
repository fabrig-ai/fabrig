//! First person-facing routes from the same projection as the Inbox (domain/tasks/history.md, 2).
use crate::{Core, Limits};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue};
use tasks::timeline::{NeedIdentity, NeedObject, NeedQuestion, NeedScope, NeedText, PersonForm};

pub(super) fn projected(
    core: &mut Core,
    env: &Env<Limits>,
    link: u64,
    entries: &[people::Entry],
    pending: &mut Queue<tasks::Request>,
) {
    if !core.start_opened() {
        return;
    }
    let source = people::NeedSource::Task(link);
    for (index, entry) in entries.iter().enumerate() {
        if core.people.projected_need(source, entry.kind)
            || seen(entries.get(..index).expect("earlier projections"), entry.kind)
            || !core.open_project(entry.project)
        {
            continue;
        }
        let Some((asker, object, facts)) = question(core, &env.limits, *entry) else { continue };
        let mut audience = List::with_capacity(u32::try_from(entries.len()).expect("bounded inbox projection"));
        for route in entries {
            if route.kind != entry.kind || route.project != entry.project || route.task != entry.task {
                continue;
            }
            let address = match route.whom {
                people::Whom::Person(person) => tasks::PersonAddress::Person(person),
                people::Whom::Role { project, role } if project == entry.project => tasks::PersonAddress::Role(role),
                people::Whom::Role { .. } => continue,
            };
            if !audience.as_slice().contains(&address) {
                audience.push(address).expect("subset of routes");
            }
        }
        core.tasks.expose_need(
            asker,
            NeedIdentity { task: link, object },
            facts,
            NeedScope { project: entry.project, audience: audience.into_boxed() },
            env.wall,
            pending,
        );
    }
}

fn seen(entries: &[people::Entry], kind: people::EntryKind) -> bool {
    for entry in entries {
        if entry.kind == kind {
            return true;
        }
    }
    false
}

fn question(core: &Core, limits: &Limits, entry: people::Entry) -> Option<(u64, NeedObject, NeedQuestion)> {
    let row = core.tasks.task(entry.task)?;
    let bound = limits.documents.text_bytes;
    let (object, facts) = match entry.kind {
        people::EntryKind::Question { message } => {
            let ticket = core.tasks.question_ticket(entry.task, message)?;
            if ticket.by.is_some() {
                return None;
            }
            // The Inbox link is sometimes the relay. The kept activity gives
            // the question itself, never the relay's rendering of it.
            let words = question_words(core, row.number, ticket, message)?;
            return Some((
                ticket.asker,
                NeedObject::Question { message },
                NeedQuestion::Question { words: NeedText::from_words(words, bound) },
            ));
        }
        people::EntryKind::PersonTask => {
            let form = match row.contract {
                tasks::Contract::Approval { .. } => PersonForm::Approval,
                tasks::Contract::Verdict { .. } => PersonForm::Choice,
                tasks::Contract::Report { .. } | tasks::Contract::Job { .. } | tasks::Contract::Change { .. } => {
                    PersonForm::Words
                }
            };
            (
                NeedObject::PersonTask,
                NeedQuestion::PersonTask { words: NeedText::from_words(&row.spec.words, bound), form },
            )
        }
        people::EntryKind::Proposal { proposer: people::Proposer::Task(proposer), number }
            if proposer == row.number =>
        {
            let proposal = row.proposal.as_ref()?;
            if proposal.number != number {
                return None;
            }
            (
                NeedObject::Proposal { number },
                NeedQuestion::Proposal {
                    reason: NeedText::from_words(&proposal.reason, bound),
                    kind: Core::proposal_kind(&proposal.action).0,
                },
            )
        }
        people::EntryKind::Escalation { revision } => {
            let tasks::Phase::Held { why, .. } = row.phase else { return None };
            (NeedObject::Escalation { revision }, NeedQuestion::Escalation { why })
        }
        people::EntryKind::Proposal { .. }
        | people::EntryKind::Words { .. }
        | people::EntryKind::Reply { .. }
        | people::EntryKind::ChatReply { .. } => return None,
    };
    Some((row.number, object, facts))
}

fn question_words(core: &Core, task: u64, ticket: tasks::QuestionTicket, message: u64) -> Option<&[u8]> {
    let row = core.tasks.task(task)?;
    // On the direct route the recipient's publication can precede the
    // asker's activity output. Both committed positions carry the original.
    for line in &row.question_lines {
        if line.message == message
            && line.answer.is_none()
            && let Some(fact) = core.inbox.question(row.number, line.line)
            && let tasks::Line::Words { message: number, kind: tasks::MessageKind::Question, words, .. } = &fact.line
            && *number == message
        {
            return Some(words);
        }
    }
    Some(core.open_question_fact(tasks::OpenQuestion { asker: ticket.asker, number: message, line: ticket.line })?.1)
}
