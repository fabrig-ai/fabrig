//! Decisions about a change's offered words and pending relay.
use crate::landing::{delegate_phase, delegate_state};
use alloc::boxed::Box;
use forge::change_words::{
    change_context, delegate_amendment_words, parameter_word_room, producer_amendment_words, production_words,
};
use forge::relay_route::{asking_delegate, find_question, left_words, question_words, word_message};
use forge::routing::{answer_refusal, append, takes_no_messages};
use forge::text::fit;
use jig_domain_contract::ops::{Amending, Op};
use jig_domain_contract::procedures::{ProcedureStep, StepEnd, StepNotice};
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Env, List, Map};
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as change;
use temper_engine_domain_limits::Limits;

#[expect(clippy::too_many_lines, reason = "one change step assembles its relay with its existing decision")]
#[must_use]
pub fn apply(
    forge: &forge::Domain,
    changes: &mut Map<(u64, u64), ChangeStep>,
    connector: u16,
    env: &Env<Limits>,
    task: u64,
    mut decision: ProcedureStep,
    creating_delegate: bool,
) -> ProcedureStep {
    let Some(row) = forge.procedure_context(task) else { return decision };
    let offered = row.procedure_offered.unwrap_or(0);
    let change_row = forge.change(task);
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
        Some(row) => row.delegate.as_ref(),
        None => None,
    };
    let mut messages = List::with_capacity(message_room(&decision, env.limits.tasks.batch));
    let producer = live_producer(row, delegate);
    let Inbox { asked, answer, amended, words, replies } = take(row, offered, questions, delegate, producer, env);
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
        let done = match delegate_phase(row, question.asker) {
            Some(phase) => match phase {
                tasks::Phase::Ended(_) | tasks::Phase::Closing(_) => true,
                tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } => false,
            },
            None => true,
        };
        if done {
            ended.push(question.asker).expect("at most the open questions");
        }
    }
    let (_, _, step) = forge.offered_step(task).expect("an offered change step is due");
    let released = match changes.get(&(task, step)) {
        Some(pending) => pending.released,
        None => false,
    };
    let mut blocker = None;
    for dependency in &row.pending {
        if row.started_from.contains(dependency) {
            continue;
        }
        if let Some(dependency) = forge.change(*dependency)
            && let Some(change) = change_row
            && dependency.repository != change.repository
        {
            continue;
        }
        blocker = Some(*dependency);
        break;
    }
    let can_ask = match row.requester {
        tasks::Party::Task(_) => true,
        tasks::Party::Person(_) => (!creating_delegate || env.limits.tasks.batch > 1) && decision.end == StepEnd::Wait,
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
        amend_delegate(forge, env, task, reason, &relayed.questions, &mut decision);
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
                let tasks::Party::Task(target) = row.requester else {
                    continue;
                };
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
                            .expect("one operation for a person question");
                        person_question = true;
                    }
                    tasks::Party::Deployment { .. } => {}
                }
            }
            change::RelayAct::Left { asker, number, line, answered } => {
                let tasks::Party::Task(target) = row.requester else {
                    continue;
                };
                messages
                    .push(Op::Message {
                        task: target,
                        kind: tasks::MessageKind::Words,
                        words: left_words(*asker, *number, line, *answered, env.limits.tasks.message_bytes),
                    })
                    .expect("relay respects message room");
            }
            change::RelayAct::Hold => {
                let held = crate::delegates::hold_decision(
                    forge,
                    connector,
                    env,
                    task,
                    tasks::Hold::Procedure,
                    forge::hold_account::questions_account(
                        Some(&relayed.questions),
                        env.limits.forge.change_policy.questions,
                    ),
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
    if !relayed.questions.replies.is_empty()
        && let StepEnd::Result(_) = decision.end
    {
        decision.end = StepEnd::Wait;
    }
    if let Some(notice) = notice {
        decision.notices = Box::new([notice]);
    }
    append_ops(&mut decision, messages.into_boxed());
    if relayed.questions != *questions || relayed.more || !passed.acts.is_empty() {
        let passing = Passing { words: passed, replies, person_question };
        if let Some(pending) = changes.get_mut(&(task, step)) {
            pending.relayed = Some(relayed);
            pending.passing = Some(passing);
        } else {
            changes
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

fn person_question_op(env: &Env<Limits>, row: &tasks::RunContext, person: u64, question: &change::Open) -> Op {
    let change = skein_lib::Decimal::of(row.task);
    let number = skein_lib::Decimal::of(question.number);
    let words = skein_lib::bytes::concat(&[
        b"Change ",
        change.as_bytes(),
        b" asks (question ",
        number.as_bytes(),
        b"): ",
        &question.words,
    ]);
    Op::Create {
        batch: jig_domain_contract::ops::Batch::Tasks(Box::new([question_task(
            env,
            row.authority.clone(),
            person,
            &words,
        )])),
    }
}

fn question_task(
    env: &Env<Limits>,
    mut authority: tasks::Authority,
    person: u64,
    words: &[u8],
) -> jig_domain_contract::procedures::Delegate {
    authority.tools = tasks::Tools(0);
    authority.grants = Box::new([]);
    authority.budget.spend = 0;
    authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    jig_domain_contract::procedures::Delegate {
        wake_mark: false,
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        executor: tasks::Executor::Person(tasks::PersonAddress::Person(person)),
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: fit(words, skein_lib::usize_of(env.limits.tasks.spec_bytes), "…".as_bytes()),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Report { words: env.limits.tasks.message_bytes.min(env.limits.tasks.result_bytes) },
        authority,
        deadline: tasks::Deadline::Named,
        llm: None,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: Some(tasks::WakePolicy::DEFAULT),
        tracked: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        budget: jig_domain_contract::procedures::Budget::Named,
    }
}

fn answer_notice(question: u64) -> List<u8> {
    let cap = u32::try_from(tasks::ANSWER_NOTICE_BYTES).expect("fixed notice bound");
    let mut words = List::with_capacity(cap);
    append(&mut words, b"Your answer to question ");
    append(&mut words, skein_lib::Decimal::of(question).as_bytes());
    words
}

fn held_notice(target: u64, question: u64, blocked: change::Blocked) -> StepNotice {
    let mut words = answer_notice(question);
    match blocked.dependency {
        Some(task) => {
            append(&mut words, b" is held until task ");
            append(&mut words, skein_lib::Decimal::of(task).as_bytes());
            append(&mut words, b" ends");
        }
        None => append(&mut words, b" is held until this change has message room"),
    }
    append(&mut words, b"; held since ");
    append(&mut words, &blocked.since.utc_second());
    append(&mut words, b".");
    StepNotice { question, target, words: words.into_boxed() }
}

#[must_use]
pub fn live_producer(row: &tasks::RunContext, delegate: Option<&(u64, change::Delegate)>) -> Option<u64> {
    let (child, change::Delegate::Produce) = delegate? else { return None };
    match &delegate_state(row, *child)?.phase {
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } => Some(*child),
        tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => None,
    }
}

/// questions.md, 1: a live repair or resolution keeps its opening and refreshes its context.
fn amended_context_words(
    task: u64,
    change: &tasks::RunContext,
    spec: &tasks::Spec,
    questions: &change::Questions,
    bound: u32,
) -> Option<Box<[u8]>> {
    let kept = crate::delegates::before_context(&spec.words);
    let room = usize::try_from(parameter_word_room(&spec.parameters, bound)).ok()?.checked_sub(kept.len())?;
    let block = change_context(task, change.revisions.spec, &change.spec.words, questions, false, room)?;
    Some(skein_lib::bytes::concat(&[kept, &block]))
}

fn amend_delegate(
    forge: &forge::Domain,
    env: &Env<Limits>,
    task: u64,
    reason: &[u8],
    questions: &change::Questions,
    decision: &mut ProcedureStep,
) {
    let Some(row) = forge.change(task) else { return };
    let Some((child, ref kind)) = row.delegate else { return };
    let Some(change) = forge.procedure_context(task) else { return };
    let Some(record) = delegate_state(change, child) else { return };
    match record.phase {
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } => {}
        tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => return,
    }
    let (words, reason) = match kind {
        change::Delegate::Produce => {
            let Some(words) = production_words(
                (change.revisions.spec, &change.spec.words),
                row,
                questions,
                env.limits.tasks.spec_bytes,
            ) else {
                return;
            };
            if crate::delegates::before_context(&words) == crate::delegates::before_context(&record.spec.words) {
                return;
            }
            (words, producer_amendment_words(task, change.revisions.spec, reason, env.limits.tasks.message_bytes))
        }
        change::Delegate::Repair(_) | change::Delegate::Resolve { .. } => {
            let Some(words) = amended_context_words(task, change, &record.spec, questions, env.limits.tasks.spec_bytes)
            else {
                return;
            };
            if words == record.spec.words {
                return;
            }
            (words, delegate_amendment_words(task, change.revisions.spec, reason, env.limits.tasks.message_bytes))
        }
        change::Delegate::Gate { .. }
        | change::Delegate::Merge { .. }
        | change::Delegate::Close
        | change::Delegate::Head { .. }
        | change::Delegate::Finish => return,
    };
    let mut spec = record.spec.clone();
    spec.words = words;
    append_ops(
        decision,
        Box::new([Op::Amend {
            task: child,
            revision: record.revisions.spec,
            change: Amending::Tasks {
                amendment: Box::new(tasks::Amendment {
                    wake_mark: None,
                    cadence: None,
                    name: None,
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

pub fn keep_refused_answer(
    forge: &forge::Domain,
    env: &Env<Limits>,
    task: u64,
    relayed: &change::Relayed,
    open: &mut [change::Open],
) -> Option<StepNotice> {
    let first = open.first_mut()?;
    if first.stands != change::Stands::Asked {
        return None;
    }
    let row = forge.procedure_context(task)?;
    let offered = row.procedure_offered?;
    let tasks::Party::Task(target) = row.requester else { return None };
    for word in &row.inbox {
        if word.number <= offered
            && word.from == row.requester
            && let tasks::MessageKind::Answer { question } = word.kind
        {
            let mut dependency = None;
            for act in &relayed.acts {
                if let change::RelayAct::Held { blocked, .. } = act {
                    dependency = blocked.dependency;
                    break;
                }
            }
            let blocked = change::Blocked { dependency, since: env.wall };
            first.stands = change::Stands::Held { answer: word.words.clone(), question, blocked: Some(blocked) };
            return Some(held_notice(target, question, blocked));
        }
    }
    None
}

#[must_use]
pub fn take<'a>(
    row: &'a tasks::RunContext,
    offered: u64,
    questions: &change::Questions,
    delegate: Option<&(u64, change::Delegate)>,
    producer: Option<u64>,
    env: &Env<Limits>,
) -> Inbox<'a> {
    let mut asked = List::with_capacity(u32::try_from(change::QUESTIONS_OPEN).expect("question bound fits u32"));
    let mut answer = None;
    let mut amended = List::uncapped();
    let mut words = List::uncapped();
    let mut replies = List::uncapped();
    for reply in &questions.replies {
        replies.push(reply.clone()).expect("retained replies");
    }
    let bound = env.limits.tasks.message_bytes;
    for word in &row.inbox {
        if word.number > offered {
            continue;
        }
        if questions.route != change::Route::None
            && answer.is_none()
            && let Some(open) = questions.open.first()
            && let Some(reply) = temper_engine_domain_translate::change_relay::answer_word(open, row.requester, word)
        {
            answer = Some(reply);
            continue;
        }
        let kind = match word.kind {
            tasks::MessageKind::Amendment { .. } => {
                amended.push(word.words.as_ref()).expect("offered amendments fit a list");
                continue;
            }
            tasks::MessageKind::Question => Some(word.number),
            tasks::MessageKind::Words | tasks::MessageKind::Answer { .. } => None,
            tasks::MessageKind::Result(_)
            | tasks::MessageKind::Escalation { .. }
            | tasks::MessageKind::Proposal { .. }
            | tasks::MessageKind::ProposalDecision { .. }
            | tasks::MessageKind::SettingsDecision { .. }
            | tasks::MessageKind::FinishRequested { .. }
            | tasks::MessageKind::Met { .. }
            | tasks::MessageKind::Notice { .. }
            | tasks::MessageKind::DeferralMet { .. }
            | tasks::MessageKind::Holding
            | tasks::MessageKind::HoldingReminder
            | tasks::MessageKind::HoldingMet
            | tasks::MessageKind::QuestionReminder { .. }
            | tasks::MessageKind::PassedQuestion { .. }
            | tasks::MessageKind::PassedAnswer { .. }
            | tasks::MessageKind::QuestionAnswered { .. }
            | tasks::MessageKind::QuestionOwed
            | tasks::MessageKind::NothingAwaited
            | tasks::MessageKind::QuestionEnded { .. }
            | tasks::MessageKind::Cadence { .. }
            | tasks::MessageKind::Timer { .. }
            | tasks::MessageKind::PersonStalled { .. }
            | tasks::MessageKind::EffectNotMade { .. }
            | tasks::MessageKind::News { .. } => continue,
        };
        let tasks::Party::Task(target) = word.from else { continue };
        if questions.route != change::Route::None
            && word.kind == tasks::MessageKind::Question
            && asking_delegate(delegate, target)
            && questions.open.len().saturating_add(usize::try_from(asked.len()).expect("bounded questions"))
                < change::QUESTIONS_OPEN
        {
            asked
                .push(change::Asked { asker: target, number: word.number, words: &word.words })
                .expect("question room checked");
            continue;
        }
        if word.kind == tasks::MessageKind::Words
            && word.from == row.requester
            && (producer.is_some() || !questions.waiting.is_empty())
        {
            words
                .push(change::Waiting { from: target, number: word.number, words: word.words.clone(), passed: None })
                .expect("offered words fit a list");
            continue;
        }
        let words = if let tasks::MessageKind::Answer { question } = word.kind {
            let open = if answer.is_none() { open_to(row, questions, target) } else { None };
            answer_refusal(row.task, question, open)
        } else {
            if row.requester != word.from && delegate_phase(row, target).is_none() && !row.references.contains(&target)
            {
                continue;
            }
            if word.kind == tasks::MessageKind::Words
                && questions.route != change::Route::None
                && asking_delegate(delegate, target)
            {
                REPORT_IN_FINISH.into()
            } else {
                takes_no_messages(row.requester, questions.route, bound)
            }
        };
        let words = fit(&words, usize::try_from(bound).expect("message bound"), "…".as_bytes());
        replies.push(change::Reply { target, question: kind, words }).expect("offered replies");
    }
    Inbox { replies: replies.into_boxed(), asked, answer, amended, words }
}

fn send_replies(replies: &[change::Reply], messages: &mut List<Op>, bound: u32) -> usize {
    let mut sent = 0_usize;
    for reply in replies {
        if messages.room() == 0 {
            break;
        }
        let kind = match reply.question {
            Some(question) => tasks::MessageKind::Answer { question },
            None => tasks::MessageKind::Words,
        };
        let words = fit(&reply.words, usize::try_from(bound).expect("message bound"), "…".as_bytes());
        messages.push(Op::Message { task: reply.target, kind, words }).expect("reply room checked");
        sent = sent.saturating_add(1);
    }
    sent
}

fn open_to<'a>(row: &tasks::RunContext, questions: &'a change::Questions, from: u64) -> Option<(u64, &'a [u8])> {
    let open = questions.open.first()?;
    if open.stands == change::Stands::Asked {
        for credit in &row.questions {
            if credit.answerer == tasks::Party::Task(from) {
                return Some((credit.number, &open.line));
            }
        }
    }
    None
}

/// Replace jig's reference refusal only at the two relays.
#[must_use]
pub fn refused_answer(forge: &forge::Domain, from: u64, target: u64, named: u64, bound: u32) -> Option<Box<[u8]>> {
    let open = if let Some(change) = forge.change(target) {
        match forge.procedure_context(target) {
            Some(row) => open_to(row, &change.questions, from),
            None => None,
        }
    } else {
        let closer = forge.closer(target)?;
        closer.relay.open_to(closer.goal, from)
    };
    if let Some((number, _)) = open
        && number == named
    {
        return None;
    }
    let words = answer_refusal(target, named, open);
    Some(fit(&words, usize::try_from(bound).expect("message bound"), "…".as_bytes()))
}

/// Refuse `task`'s words to `target` where `target` is the change it works for, under an enabled route.
#[must_use]
pub fn own_agents_words(forge: &forge::Domain, task: u64, target: u64) -> Option<&'static [u8]> {
    let row = forge.change(target)?;
    if row.questions.route != change::Route::None && asking_delegate(row.delegate.as_ref(), task) {
        Some(REPORT_IN_FINISH)
    } else {
        None
    }
}

/// Releasing a refused question keeps its still-live producing delegate.
#[must_use]
pub fn continuing_asker(forge: &forge::Domain, task: u64, kind: change::Delegate) -> bool {
    let Some(row) = forge.change(task) else { return false };
    let Some((child, ref current)) = row.delegate else { return false };
    if kind != *current {
        return false;
    }
    let Some(context) = forge.procedure_context(task) else { return false };
    let live = match delegate_phase(context, child) {
        Some(phase) => match phase {
            tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } => true,
            tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => false,
        },
        None => false,
    };
    if !live {
        return false;
    }
    if !row.questions.waiting.is_empty() && kind == change::Delegate::Produce {
        return true;
    }
    for question in &row.questions.open {
        if question.asker == child {
            return true;
        }
    }
    false
}

pub(super) fn append_ops(step: &mut ProcedureStep, added: Box<[Op]>) {
    if added.is_empty() {
        return;
    }
    let mut ops = List::from_boxed(core::mem::replace(&mut step.ops, Box::new([])));
    ops.raise(ops.len().saturating_add(u32::try_from(added.len()).expect("bounded added operations")));
    for op in added {
        ops.push(op).expect("room for the added operations");
    }
    step.ops = ops.into_boxed();
}

pub(super) fn message_room(step: &ProcedureStep, batch: u32) -> u32 {
    let mut used = 0_u32;
    for op in &step.ops {
        let Op::Message { .. } = op else { continue };
        used = used.saturating_add(1);
    }
    batch.checked_sub(used).expect("ordinary messages fit the step batch")
}

/// A proposed step's relay is saved only after jig admits the whole step.
#[derive(Hash, Debug)]
pub struct ChangeStep {
    pub delegate: Option<AdmittingDelegate>,
    pub relayed: Option<change::Relayed>,
    pub refusal: Option<Box<[u8]>>,
    pub released: bool,
    pub passing: Option<Passing>,
}

#[derive(Hash, Debug)]
pub struct AdmittingDelegate {
    pub kind: change::Delegate,
    pub close_at: Option<change::CloseAt>,
    pub recipe: Option<Box<[u8]>>,
}

#[derive(Hash, Debug)]
pub struct Passing {
    pub words: change::Passed,
    /// If admission instead holds and consumes the inbox, none of these replies went out.
    pub replies: Box<[change::Reply]>,
    pub person_question: bool,
}

#[derive(Debug)]
pub struct Inbox<'a> {
    pub replies: Box<[change::Reply]>,
    pub asked: List<change::Asked<'a>>,
    pub answer: Option<change::RelayAnswer<'a>>,
    pub amended: List<&'a [u8]>,
    pub words: List<change::Waiting>,
}

const REPORT_IN_FINISH: &[u8] =
    b"Your report goes in finish; this change takes no words. To ask: message target=this change, form=question.";
