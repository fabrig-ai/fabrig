//! Live reciprocal introductions and message visibility (domain/tasks/messages.md, section 5).
//! The task row keeps introduced peers; delegation links are implicit. The root
//! supplies a current run identity, and this child checks the live graph.
use crate::domain::{Domain, entrance, publish, record, refused, task_mut};
use crate::{Limits, Party, Refusal, Request};
use skein_lib::{Env, List, Queue, ReplyTo};

pub(crate) fn allows(domain: &Domain, source: u64, target: u64) -> bool {
    let Some(task) = record(domain, source) else { return false };
    task.requester == Party::Task(target)
        || crate::batch::contains(&task.delegates, target)
        || crate::batch::contains(&task.references, target)
        || crate::gathering::reaches(domain, source, target)
}

impl Domain {
    /// Authenticate the original addressee before the core looks for its reader.
    #[must_use]
    pub fn message_reference(&self, source: u64, target: u64) -> bool {
        allows(self, source, target)
    }
}

pub(crate) fn introduce(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    by: u64,
    left: u64,
    right: u64,
    out: &mut Queue<Request>,
) {
    let to = match entrance(domain, to, by) {
        Ok(to) => to,
        Err((to, why)) => return refused(to, Some(by), why, out),
    };
    let Some(left_row) = record(domain, left) else {
        return refused(to, Some(left), Refusal::Unknown, out);
    };
    let Some(right_row) = record(domain, right) else {
        return refused(to, Some(right), Refusal::Unknown, out);
    };
    if left == right || left_row.project != right_row.project || !allows(domain, by, left) || !allows(domain, by, right)
    {
        return refused(to, None, Refusal::Reference, out);
    }
    for (task, peer) in [(left, right), (right, left)] {
        let row = record(domain, task).expect("preflighted live peer");
        if !crate::batch::contains(&row.references, peer)
            && row.references.len() >= skein_lib::length::usize_of(env.limits.references)
        {
            let project = row.project;
            return crate::capacity::refuse(
                domain,
                env,
                to,
                Some(task),
                Refusal::Busy,
                crate::Capacity {
                    project: Some(project),
                    by: Party::Task(by),
                    action: crate::CapacityAction::Introduce { left, right },
                    cause: crate::CapacityCause::References { limit: env.limits.references },
                },
                out,
            );
        }
    }
    for (task, peer) in [(left, right), (right, left)] {
        let row = task_mut(domain, task).expect("preflighted live peer");
        let mut references = List::with_capacity(env.limits.references);
        for number in &row.record.references {
            references.push(*number).expect("references bounded");
        }
        if !crate::batch::contains(references.as_slice(), peer) {
            references.push(peer).expect("reference room preflighted");
        }
        row.record.references = references.into_boxed();
        publish(domain, env, task, out);
    }
    out.push(Request::Done { reply_to: to });
}

pub(crate) fn end(domain: &mut Domain, env: &Env<Limits>, ended: u64, out: &mut Queue<Request>) {
    crate::questions::holdings::escalation::task_ended(domain, ended, env.wall);
    let ending = record(domain, ended).expect("ending task still indexed");
    let procedure = match ending.executor() {
        crate::Executor::Procedure { .. } => true,
        crate::Executor::Agent { .. } | crate::Executor::Person(_) | crate::Executor::Job { .. } => false,
    };
    let outgoing = ending.questions.clone();
    crate::cards::cancel_for(domain, env, ended, None, out);
    for credit in outgoing {
        crate::deferrals::leave(domain, &env.limits, ended, &credit);
        match credit.asked {
            Party::Task(asked) => {
                crate::questions::forget_received(domain, env, asked, credit.number);
            }
            Party::Person(_) | Party::Deployment { .. } => {}
        }
    }
    let mut peers = List::with_capacity(env.limits.tasks);
    let mut notices = List::with_capacity(env.limits.tasks);
    for (number, _) in &domain.names {
        if *number != ended {
            let row = record(domain, *number).expect("indexed task");
            if procedure {
                for credit in &row.notice_credits {
                    if credit.asker == ended {
                        notices.push(*number).expect("live task count bounded");
                        break;
                    }
                }
            }
            let mut owed = false;
            for credit in &row.questions {
                if credit.asked == Party::Task(ended) || credit.ticket(*number).current_task() == Some(ended) {
                    owed = true;
                }
            }
            if owed {
                peers.push(*number).expect("live peer count bounded");
            }
        }
    }
    for target in notices.into_boxed() {
        crate::notice_room::end_asker(domain, &env.limits, target, ended);
    }
    for number in peers.into_boxed() {
        let old = record(domain, number).expect("live peer").questions.clone();
        for credit in &old {
            if credit.asked == Party::Task(ended) || credit.ticket(number).current_task() == Some(ended) {
                crate::deferrals::leave(domain, &env.limits, number, credit);
            }
        }
        let row = task_mut(domain, number).expect("live peer");
        let mut ended_questions = List::with_capacity(env.limits.inbox_messages);
        let mut credits = List::with_capacity(env.limits.inbox_messages);
        for credit in &row.record.questions {
            if credit.asked == Party::Task(ended) {
                ended_questions.push(credit.number).expect("credit subset");
            } else {
                credits.push(credit.clone()).expect("credit subset bounded");
            }
        }
        row.record.questions = credits.into_boxed();
        for question in ended_questions.into_boxed() {
            crate::questions::holdings::conditions::answer_ended(domain, env, number, question, out);
            crate::cards::cancel_for(domain, env, number, Some(question), out);
            crate::questions::owe(domain, number, question);
        }
        crate::questions::changed(domain, number);
    }
}
