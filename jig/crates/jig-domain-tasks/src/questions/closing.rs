//! A listed conversation's close (jig/docs/design/domain/people/cards.md, 5).
use crate::domain::{Domain, publish, record, task_mut};
use crate::{Executor, Limits, MessageKind, Party, QuestionCredit, QuestionOffer, Request};
use skein_lib::{Env, List, Queue, Set};

fn listed(domain: &Domain, row: &crate::TaskRecord) -> bool {
    if !row.flags.conversation {
        return false;
    }
    match row.executor() {
        Executor::Agent { charter } => domain.answering_charters.contains(&charter),
        Executor::Procedure { .. } | Executor::Job { .. } | Executor::Person(_) => false,
    }
}

pub(crate) fn begin(domain: &mut Domain, task: u64) {
    if let Some(row) = record(domain, task)
        && listed(domain, row)
    {
        domain.closing_conversations.insert(task).expect("one place per live conversation");
    }
}

/// A question arriving during a grace goes straight to the person, not to the run.
pub(crate) fn arrival(domain: &mut Domain, task: u64) -> bool {
    if let Some(row) = record(domain, task)
        && row.grace.is_some()
        && listed(domain, row)
    {
        domain.closing_conversations.insert(task).expect("one place per live conversation");
        return true;
    }
    false
}

/// Read the topology and phases after all the compound's moves and cancels,
/// but before any row can retire. Only surviving askers get an offer.
pub(crate) fn apply(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    if domain.closing_conversations.is_empty() {
        return;
    }
    let closing = core::mem::replace(&mut domain.closing_conversations, Set::with_capacity(env.limits.tasks));
    for &conversation in &closing {
        for &card in &domain.live_cards(conversation) {
            crate::closing::cancel_card(domain, env, card, out);
        }
    }
    for asker in crate::domain::snapshot(domain, env.limits.tasks).into_boxed() {
        let row = record(domain, asker).expect("live asker");
        let survives = crate::moving::mutable(&row.phase);
        let mut affected = List::uncapped();
        for credit in &row.questions {
            if let Some(holder) = closing_holder(&closing, asker, credit) {
                let requester = record(domain, holder).expect("closing holder still live").requester;
                let person = match requester {
                    Party::Person(person) if survives => Some(person),
                    Party::Person(_) | Party::Task(_) | Party::Deployment { .. } => None,
                };
                affected.push((credit.number, person)).expect("outgoing credit subset");
            }
        }
        if affected.is_empty() {
            continue;
        }
        for (question, person) in affected.into_boxed() {
            let credit =
                crate::deferrals::credit(domain, asker, question).expect("affected question remains open").clone();
            finish_holding(domain, env, asker, &credit);
            if let Some(person) = person {
                to_person(domain, env, asker, &credit, person);
            } else {
                super::forget_credit(domain, env, asker, credit.number);
                super::holdings::conditions::answer_ended(domain, env, asker, credit.number, out);
                super::owe(domain, asker, credit.number);
            }
        }
        // Refresh the passed-question index before closing progress reads it.
        publish(domain, env, asker, out);
    }
}

fn closing_holder(closing: &Set<u64>, asker: u64, credit: &QuestionCredit) -> Option<u64> {
    if let Some(holder) = credit.ticket(asker).current_task()
        && closing.contains(&holder)
    {
        return Some(holder);
    }
    for party in [credit.answerer, credit.asked] {
        match party {
            Party::Task(holder) if closing.contains(&holder) => return Some(holder),
            Party::Task(_) | Party::Person(_) | Party::Deployment { .. } => {}
        }
    }
    None
}

fn finish_holding(domain: &mut Domain, env: &Env<Limits>, asker: u64, credit: &QuestionCredit) {
    crate::deferrals::leave(domain, &env.limits, asker, credit);
    let task = match credit.asked {
        Party::Task(task) => task,
        Party::Person(_) => asker,
        Party::Deployment { .. } => unreachable!("question addressees are tasks or people"),
    };
    super::forget_received(domain, env, task, credit.number);
    if let Some(row) = task_mut(domain, task) {
        let mut kept = List::with_capacity(env.limits.inbox_messages);
        for word in &row.record.inbox {
            if word.number != credit.number || word.kind != MessageKind::Question {
                kept.push(word.clone()).expect("inbox subset");
            }
        }
        row.record.inbox = kept.into_boxed();
    }
}

fn to_person(domain: &mut Domain, env: &Env<Limits>, asker: u64, old: &QuestionCredit, person: u64) {
    let credit = crate::deferrals::credit_mut(domain, asker, old.number).expect("question still open");
    // The party offer is keyed by the surviving asker, not a row that can end.
    // Keep the original address for the asker's answer, not as another holder.
    if credit.passed.is_none() {
        match old.asked {
            Party::Task(task) => credit.passed = Some(crate::Passed { task, requester: false }),
            Party::Person(_) | Party::Deployment { .. } => {}
        }
    }
    credit.asked = Party::Person(person);
    credit.answerer = Party::Person(person);
    credit.offer = Some(QuestionOffer {
        holder: crate::EscalationHolder::Person(person),
        since: env.wall,
        relay: None,
        holding: None,
        context: None,
    });
    super::changed(domain, asker);
}
