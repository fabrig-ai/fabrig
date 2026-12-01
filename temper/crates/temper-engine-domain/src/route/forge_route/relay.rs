//! The root's half of a change's relay (temper/docs/design/domain/forge/change/questions.md, 1;
//! temper/docs/design/domain/copies/README.md, 5).
pub(super) use super::forge::relay_route::questions_held;
use super::forge::relay_route::{find_question, has_ask, left_words, question_words, word_message};
use super::forge::text::fit;
use super::{Box, Domain, Env, Limits, List, ProcedureStep, StepEnd, append, forge_change as change, holds, tasks};
use jig_domain_contract::ops::{Amending, Op, Why};
use temper_engine_domain_translate::change_relay::{
    Inbox, answer_notice, held_notice, keep_refused_answer, send_replies, take,
};

pub(in crate::route) fn live_producer(domain: &Domain, delegate: Option<(u64, change::Delegate)>) -> Option<u64> {
    temper_engine_domain_translate::change_relay::live_producer(domain.tasks(), delegate)
}

pub(crate) fn refused_answer(domain: &Domain, from: u64, target: u64, named: u64, bound: u32) -> Option<Box<[u8]>> {
    temper_engine_domain_translate::change_relay::refused_answer(
        &domain.forge,
        domain.tasks(),
        from,
        target,
        named,
        bound,
    )
}

pub(crate) fn own_agents_words(domain: &Domain, task: u64, target: u64) -> Option<&'static [u8]> {
    temper_engine_domain_translate::change_relay::own_agents_words(&domain.forge, task, target)
}

/// A proposed step's relay is saved only after jig admits the whole step.
#[derive(Hash, Debug)]
pub(crate) struct ChangeStep {
    pub(crate) delegate: Option<(change::Delegate, Option<change::CloseAt>)>,
    pub(crate) relayed: Option<change::Relayed>,
    pub(crate) refusal: Option<Box<[u8]>>,
    pub(crate) released: bool,
    pub(crate) passing: Option<Passing>,
}

#[derive(Hash, Debug)]
pub(crate) struct Passing {
    words: change::Passed,
    /// If admission instead holds and consumes the inbox, none of these replies went out.
    replies: Box<[change::Reply]>,
    /// When made, the first task in the batch carries the open head's question.
    pub(crate) person_question: bool,
}

pub(super) fn apply(domain: &mut Domain, env: &Env<Limits>, task: u64, decision: ProcedureStep) -> ProcedureStep {
    apply_with_delegate(domain, env, task, decision, false)
}

#[expect(clippy::too_many_lines, reason = "one change step assembles its relay with its existing decision")]
pub(super) fn apply_with_delegate(
    domain: &mut Domain,
    env: &Env<Limits>,
    task: u64,
    mut decision: ProcedureStep,
    creating_delegate: bool,
) -> ProcedureStep {
    let tasks = &domain.engine.core().tasks;
    let Some(row) = tasks.task(task) else { return decision };
    let offered = tasks.procedure_offered(task).unwrap_or(0);
    let change_row = domain.forge.change(task);
    let questions = match change_row {
        Some(row) => &row.questions,
        None => &change::Questions::default(),
    };
    // With no offered words or retained relay work there is no step to
    // propose. In particular, a held answer is still open and must be tried.
    if offered == 0
        && questions.open.is_empty()
        && questions.waiting.is_empty()
        && questions.replies.is_empty()
        && questions.amended.len() <= change::AMENDMENTS_KEPT
    {
        return decision;
    }
    let delegate = match change_row {
        Some(row) => row.delegate,
        None => None,
    };
    let mut messages = List::with_capacity(super::message_room(&decision, env.limits.tasks.batch));
    let producer = live_producer(domain, delegate);
    let Inbox { asked, answer, amended, words, replies } =
        take(row, offered, questions, delegate, producer, env.limits.tasks.message_bytes);
    let sent = send_replies(&replies, &mut messages, env.limits.tasks.message_bytes);
    let passed =
        change::pass(questions, words.as_slice(), producer, usize::try_from(messages.room()).expect("bounded batch"));
    for act in &passed.acts {
        messages
            .push(word_message(act, row.requester, questions.route, env.limits.tasks.message_bytes))
            .expect("passing respects message room");
    }
    let mut passing_questions = questions.clone();
    passing_questions.waiting.clone_from(&passed.waiting);
    passing_questions.replies = replies.get(sent..).expect("sent reply prefix").into();
    let mut ended = List::with_capacity(u32::try_from(change::QUESTIONS_OPEN).expect("question bound fits u32"));
    for question in &questions.open {
        let done = match tasks.task(question.asker) {
            Some(task) => match task.phase {
                tasks::Phase::Ended(_) | tasks::Phase::Closing(_) => true,
                tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } => false,
            },
            None => true,
        };
        if done {
            ended.push(question.asker).expect("at most the open questions");
        }
    }
    let (_, _, step) = tasks.procedure_due(task).expect("an offered change step is due");
    let released = match domain.forge_delegating.get(&(task, step)) {
        Some(pending) => pending.released,
        None => false,
    };
    let mut blocker = None;
    for dependency in &row.waiting_on {
        if row.started_from.contains(dependency) {
            continue;
        }
        if let Some(dependency) = domain.forge.change(*dependency)
            && let Some(change) = change_row
            && dependency.repository != change.repository
        {
            continue;
        }
        blocker = Some(*dependency);
        break;
    }
    // A person task shares the create batch with any forge delegate this step makes.
    let person_room = !creating_delegate || env.limits.tasks.batch > 1;
    let can_ask = match row.requester {
        tasks::Party::Task(_) => true,
        tasks::Party::Person(_) => person_room && decision.end == StepEnd::Wait,
        tasks::Party::Deployment { .. } => false,
    };
    let heard = change::RelayHeard {
        revision: row.revisions.spec,
        amended: amended.as_slice(),
        message_bytes: usize::try_from(env.limits.tasks.message_bytes).expect("message bound"),
        asked: asked.as_slice(),
        answer,
        can_ask,
        ended: ended.as_slice(),
        released,
        dependency: blocker,
        now: env.wall,
    };
    let mut relayed = change::relay(
        &passing_questions,
        &heard,
        &env.limits.forge.change_policy,
        usize::try_from(messages.room()).expect("bounded batch"),
    );
    if let Some(reason) = amended.as_slice().last() {
        amend_delegate(domain, env, task, reason, &relayed.questions, &mut decision);
    }
    let mut notice = None;
    let mut person_question = false;
    for act in &relayed.acts {
        match act {
            change::RelayAct::Answer { asker, number, words } => {
                messages
                    .push(Op::Message {
                        task: *asker,
                        kind: tasks::MessageKind::Answer { question: *number },
                        words: fit(
                            words,
                            usize::try_from(env.limits.tasks.message_bytes).expect("message bound"),
                            "…".as_bytes(),
                        ),
                    })
                    .expect("relay respects message room");
            }
            change::RelayAct::Held { question, blocked } => {
                if let tasks::Party::Task(target) = row.requester {
                    notice = Some(held_notice(target, *question, *blocked));
                }
            }
            change::RelayAct::Delivered { question, since, asker } => {
                let tasks::Party::Task(target) = row.requester else { continue };
                let mut words = answer_notice(*question);
                append(&mut words, b", held since ");
                append(&mut words, &since.utc_second());
                append(&mut words, b", is delivered to task ");
                append(&mut words, skein_lib::Decimal::of(*asker).as_bytes());
                append(&mut words, b".");
                messages
                    .push(Op::Message { task: target, kind: tasks::MessageKind::Words, words: words.into_boxed() })
                    .expect("relay reserves ordinary room for delivery and its notice together");
            }
            change::RelayAct::Ask { asker, number, reasons } => {
                let question =
                    find_question(&relayed.questions.open, *asker, *number).expect("an asked question stays open");
                match row.requester {
                    tasks::Party::Task(target) => messages
                        .push(Op::Message {
                            task: target,
                            kind: tasks::MessageKind::Question,
                            words: question_words(&question.words, reasons, env.limits.tasks.message_bytes),
                        })
                        .expect("relay respects message room"),
                    tasks::Party::Person(person) => {
                        messages
                            .push(person_question_op(env, row, person, question))
                            .expect("relay reserves one operation for a question");
                        person_question = true;
                    }
                    tasks::Party::Deployment { .. } => {}
                }
            }
            change::RelayAct::Left { asker, number, line, answered } => {
                let tasks::Party::Task(target) = row.requester else { continue };
                messages
                    .push(Op::Message {
                        task: target,
                        kind: tasks::MessageKind::Words,
                        words: left_words(*asker, *number, line, *answered, env.limits.tasks.message_bytes),
                    })
                    .expect("relay respects message room");
            }
            change::RelayAct::Hold => {
                let held = holds::decision(
                    domain,
                    env,
                    task,
                    holds::questions_account(Some(&relayed.questions), env.limits.forge.change_policy.questions),
                );
                decision.end = held.end;
                let mut ops = List::from_boxed(core::mem::replace(&mut decision.ops, Box::new([])));
                for at in 0..ops.len() {
                    if let Some(Op::Create { .. }) = ops.get(at) {
                        drop(ops.swap_remove(at));
                        break;
                    }
                }
                decision.ops = ops.into_boxed();
                // A hold has no relay messages; keep its requester account first.
                for message in held.ops {
                    if messages.room() > 0 {
                        messages.push(message).expect("hold account room checked");
                    }
                }
            }
        }
    }
    relayed.more |= passed.more || !relayed.questions.replies.is_empty();
    if !person_room
        && decision.end == StepEnd::Wait
        && let tasks::Party::Person(_) = row.requester
        && let Some(question) = relayed.questions.open.first()
        && question.stands == change::Stands::Taken
    {
        relayed.more = true;
    }
    if !relayed.questions.replies.is_empty()
        && let StepEnd::Result(_) = decision.end
    {
        decision.end = StepEnd::Wait;
    }
    if let Some(notice) = notice {
        decision.notices = Box::new([notice]);
    }
    super::append_ops(&mut decision, messages.into_boxed());
    if relayed.questions != *questions || relayed.more || !passed.acts.is_empty() {
        let passing = Passing { words: passed, replies, person_question };
        if let Some(pending) = domain.forge_delegating.get_mut(&(task, step)) {
            pending.relayed = Some(relayed);
            pending.passing = Some(passing);
        } else {
            domain
                .forge_delegating
                .insert(
                    (task, step),
                    ChangeStep {
                        delegate: None,
                        relayed: Some(relayed),
                        refusal: None,
                        released: false,
                        passing: Some(passing),
                    },
                )
                .expect("one pending relay per change");
        }
    }
    decision
}

fn person_question_op(env: &Env<Limits>, row: &tasks::TaskRecord, person: u64, question: &change::Open) -> Op {
    let change = skein_lib::Decimal::of(row.number);
    let number = skein_lib::Decimal::of(question.number);
    let words = skein_lib::bytes::concat(&[
        b"Change ",
        change.as_bytes(),
        b" asks (question ",
        number.as_bytes(),
        b"): ",
        &question.words,
    ]);
    super::create(super::follow_route::question_task(env, row.authority.clone(), person, &words))
}

// The fixed text, two u64 decimals and a UTC second fit the notice bound.
fn amend_delegate(
    domain: &Domain,
    env: &Env<Limits>,
    task: u64,
    reason: &[u8],
    questions: &change::Questions,
    decision: &mut ProcedureStep,
) {
    let Some(row) = domain.forge.change(task) else { return };
    let Some((child, kind)) = row.delegate else { return };
    let Some(record) = domain.engine.core().tasks.task(child) else { return };
    match record.phase {
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } => {}
        tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => return,
    }
    let Some(change) = domain.engine.core().tasks.task(task) else { return };
    let (words, reason) = match kind {
        change::Delegate::Produce => {
            let Some(words) = super::production_words(
                (change.revisions.spec, &change.spec.words),
                row,
                questions,
                env.limits.tasks.spec_bytes,
            ) else {
                return;
            };
            if super::before_context(&words) == super::before_context(&record.spec.words) {
                return;
            }
            (
                words,
                super::producer_amendment_words(task, change.revisions.spec, reason, env.limits.tasks.message_bytes),
            )
        }
        change::Delegate::Repair(_) | change::Delegate::Resolve { .. } => {
            let Some(words) =
                super::amended_context_words(task, change, &record.spec, questions, env.limits.tasks.spec_bytes)
            else {
                return;
            };
            if words == record.spec.words {
                return;
            }
            (
                words,
                super::delegate_amendment_words(task, change.revisions.spec, reason, env.limits.tasks.message_bytes),
            )
        }
        change::Delegate::Gate { .. }
        | change::Delegate::Merge { .. }
        | change::Delegate::Close
        | change::Delegate::Head { .. }
        | change::Delegate::Finish => return,
    };
    let mut spec = record.spec.clone();
    spec.words = words;
    super::append_ops(
        decision,
        Box::new([Op::Amend {
            task: child,
            revision: record.revisions.spec,
            change: Amending::Tasks {
                amendment: Box::new(tasks::Amendment {
                    tracked: None,
                    addressed: None,
                    instructions: None,
                    release: None,
                    spec: Some(spec),
                    wake: None,
                    dependencies: None,
                    authority: None,
                    llm: None,
                    reason,
                }),
                keep_parameters: false,
            },
        }]),
    );
}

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
    let notice = keep_refused_answer(domain.tasks(), env.wall, task, &relayed, &mut open);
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
        let mut row = domain.engine.core().tasks.task(task).expect("change row").clone();
        row.requester = tasks::Party::Person(1);
        for (from, kind, stands, expected) in [
            (row.requester, tasks::MessageKind::Answer { question: 11 }, change::Stands::Asked, true),
            (tasks::Party::Person(2), tasks::MessageKind::Answer { question: 11 }, change::Stands::Asked, false),
            (row.requester, tasks::MessageKind::Words, change::Stands::Asked, false),
            (row.requester, tasks::MessageKind::Answer { question: 11 }, change::Stands::Taken, false),
        ] {
            let words = b"Keep both";
            row.inbox = Box::new([tasks::Word {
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
            let taken = take(&row, 12, &questions, None, None, env.limits.tasks.message_bytes);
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
        let mut row = domain.engine.core().tasks.task(task).unwrap().clone();
        let requester = 48;
        row.requester = tasks::Party::Task(requester);
        row.inbox = Box::new([tasks::Word {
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
        let questions = question(change::Stands::Taken);
        let taken = take(&row, 12, &questions, None, None, env.limits.tasks.message_bytes);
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
