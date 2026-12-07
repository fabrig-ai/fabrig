//! The root's half of a change's relay (temper/docs/design/domain/forge/change/questions.md, 1;
//! temper/docs/design/domain/copies/README.md, 5).
pub(super) use super::forge::relay_route::questions_held;
use super::forge::relay_route::{find_question, has_ask};
use super::{Box, Domain, Env, Limits, List, ProcedureStep, StepEnd, append, forge_change as change, holds, tasks};
use jig_domain_contract::ops::Why;

pub use temper_engine_domain_procedures::relay::ChangeStep;
/// A refused Ask stays taken; commit its failed-effect hold without retrying the full inbox.
pub(crate) fn refused(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    step: u64,
    pending: ChangeStep,
    why: &Why,
) -> bool {
    let Why::Problem(problem) = why else { return false };
    let Some(mut relayed) = pending.relayed else { return false };
    let passing = match &pending.passing {
        Some(passed) => !passed.words.acts.is_empty(),
        None => false,
    };
    if (!has_ask(&relayed.acts) && !passing) || problem.why != tasks::Refusal::Busy {
        return false;
    }
    let Some(capacity) = problem.capacity else { return false };
    let tasks::CapacityCause::Inbox { task: full, messages, bytes } = capacity.cause else { return false };
    let mut words = List::with_capacity(tasks::HOLD_ACCOUNT_BYTES);
    append(&mut words, b"task ");
    append(&mut words, skein_lib::Decimal::of(full).as_bytes());
    append(&mut words, b" busy: its inbox is full (at most ");
    append(&mut words, skein_lib::Decimal::of(u64::from(messages)).as_bytes());
    append(&mut words, b" messages and ");
    append(&mut words, skein_lib::Decimal::of(u64::from(bytes)).as_bytes());
    append(&mut words, b" bytes, counting the room it keeps for the answers to its open questions, its delegates' results and a proposal's decision); room returns as those arrive and are read: retry then, or ask fewer at once");
    let words = words.into_boxed();
    let Some(row) = domain.forge.change(task) else { return false };
    let mut open = List::with_capacity(u32::try_from(change::QUESTIONS_OPEN).expect("question bound fits u32"));
    for question in &row.questions.open {
        open.push(question.clone()).expect("current questions fit");
    }
    for question in &relayed.questions.open {
        if find_question(open.as_slice(), question.asker, question.number).is_none() {
            open.push(change::Open { stands: change::Stands::Taken, ..question.clone() })
                .expect("proposed questions fit");
        }
    }
    let mut open = open.into_boxed();
    let notice =
        temper_engine_domain_procedures::relay::keep_refused_answer(&domain.forge, env, task, &relayed, &mut open);
    let (waiting, replies) = match pending.passing {
        Some(passed) => (passed.words.retained, passed.replies),
        None => (row.questions.waiting.clone(), row.questions.replies.clone()),
    };
    let answered = relayed.questions.answered;
    relayed.questions = change::Questions { open, waiting, answered, replies, ..row.questions.clone() };
    relayed.acts = Box::new([]);
    relayed.more = false;
    // Keep the refusal on the hold without sending it as an ordinary message.
    let mut decision = ProcedureStep::new(StepEnd::HoldFrom {
        why: tasks::Hold::EffectFailed,
        source: Box::new(holds::source(domain, None, words.clone())),
    });
    decision.notices = match notice {
        Some(notice) => Box::new([notice]),
        None => Box::new([]),
    };
    domain
        .forge_delegating
        .insert(
            (task, step),
            ChangeStep { delegate: None, relayed: Some(relayed), refusal: Some(words), released: false, passing: None },
        )
        .expect("the refused step's slot is free");
    domain.work.push(super::super::procedure_step(
        domain.config.forge_connector,
        task,
        step,
        super::CHANGE_CODE,
        decision,
    ));
    if domain.facts.try_push(crate::Fact::StepRefused { task, step, problem: problem.clone() }).is_err() {
        domain.facts_lost = domain.facts_lost.saturating_add(1);
    }
    true
}

pub(super) use temper_engine_domain_procedures::landing::delegate_phase;

#[expect(clippy::manual_find, reason = "step code scans the admitted delegates without a closure")]
pub(in crate::route) fn delegate_state(
    row: &tasks::RunContext,
    task: u64,
) -> Option<&jig_domain_contract::ops::DelegateState> {
    for child in &row.delegates {
        if child.task == task {
            return Some(child);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(stands: change::Stands) -> change::Questions {
        change::Questions {
            route: change::Route::Up,
            open: Box::new([change::Open {
                asker: 50,
                number: 9,
                line: b"Which one?".as_slice().into(),
                words: b"Which one?".as_slice().into(),
                person: None,
                stands,
            }]),
            ..change::Questions::default()
        }
    }

    #[test]
    fn take_accepts_only_the_person_requesters_answer_to_an_asked_question() {
        let (domain, env, task) =
            crate::tests::live_task(None, tasks::Executor::Procedure { connector: 0, code: super::super::CHANGE_CODE });
        let mut row = domain.forge.procedure_context(task).expect("change context").clone();
        row.requester = tasks::Party::Person(1);
        for (from, kind, stands, expected) in [
            (row.requester, tasks::MessageKind::Answer { question: 11 }, change::Stands::Asked, true),
            (tasks::Party::Person(2), tasks::MessageKind::Answer { question: 11 }, change::Stands::Asked, false),
            (row.requester, tasks::MessageKind::Words, change::Stands::Asked, false),
            (row.requester, tasks::MessageKind::Answer { question: 11 }, change::Stands::Taken, false),
        ] {
            let words = b"Keep both";
            row.inbox = Box::new([tasks::Word {
                forced: false,
                number: 12,
                from,
                kind,
                words: words.as_slice().into(),
                at: env.wall,
                hits: 1,
                eligible: true,
                each: false,
                passed: None,
            }]);
            let questions = question(stands);
            let taken = temper_engine_domain_procedures::relay::take(&row, 12, &questions, None, None, &env);
            assert!(taken.replies.is_empty());
            assert!(taken.words.is_empty());
            if expected {
                let answer = taken.answer.expect("requester's answer taken");
                assert_eq!((answer.question, answer.words), (11, words.as_slice()));
            } else {
                assert!(taken.answer.is_none());
            }
        }
    }

    #[test]
    fn take_refuses_an_answer_before_the_question_is_asked() {
        let (domain, mut env, task) =
            crate::tests::live_task(None, tasks::Executor::Procedure { connector: 0, code: super::super::CHANGE_CODE });
        env.limits.tasks.message_bytes = 128;
        let mut row = domain.forge.procedure_context(task).unwrap().clone();
        let requester = 48;
        row.requester = tasks::Party::Task(requester);
        row.inbox = Box::new([tasks::Word {
            forced: false,
            number: 12,
            from: row.requester,
            kind: tasks::MessageKind::Answer { question: 11 },
            words: b"Keep both".as_slice().into(),
            at: env.wall,
            hits: 1,
            eligible: true,
            each: false,
            passed: None,
        }]);
        let questions = change::Questions {
            route: change::Route::Up,
            open: Box::new([change::Open {
                asker: 50,
                number: 9,
                line: b"Which one?".as_slice().into(),
                words: b"Which one?".as_slice().into(),
                person: None,
                stands: change::Stands::Taken,
            }]),
            ..change::Questions::default()
        };
        let taken = temper_engine_domain_procedures::relay::take(&row, 12, &questions, None, None, &env);
        assert!(taken.answer.is_none());
        let [reply] = taken.replies.as_ref() else { panic!("one reply: {:?}", taken.replies) };
        assert_eq!(reply.target, requester);
        assert!(reply.question.is_none());
        let number = skein_lib::Decimal::of(task);
        let text = skein_lib::bytes::concat(&[
            b"Task ",
            number.as_bytes(),
            b" has no question open to you; read_task on task ",
            number.as_bytes(),
            b" shows its questions.",
        ]);
        assert_eq!(reply.words, text);
    }
}
