//! Translate the change relay's inbox, notices and replies (temper/docs/design/domain/forge/change/questions.md, 1).
use alloc::boxed::Box;
use forge::relay_route::asking_delegate;
use forge::routing::{answer_refusal, append, takes_no_messages};
use forge::text::fit;
use jig_domain_contract::ops::Op;
use jig_domain_core::StepNotice;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{List, Wall};
use temper_engine_domain_forge as forge;
use temper_engine_domain_forge_change as change;

#[must_use]
pub fn answer_notice(question: u64) -> List<u8> {
    let cap = u32::try_from(tasks::ANSWER_NOTICE_BYTES).expect("fixed notice bound");
    let mut words = List::with_capacity(cap);
    append(&mut words, b"Your answer to question ");
    append(&mut words, skein_lib::Decimal::of(question).as_bytes());
    words
}

#[must_use]
pub fn held_notice(target: u64, question: u64, blocked: change::Blocked) -> StepNotice {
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
pub fn live_producer(core: &jig_domain_core::Core, delegate: Option<(u64, change::Delegate)>) -> Option<u64> {
    let tasks = &core.tasks;
    let (child, change::Delegate::Produce) = delegate? else { return None };
    let record = tasks.task(child)?;
    match record.phase {
        tasks::Phase::Waiting | tasks::Phase::Active(_) | tasks::Phase::Held { .. } => Some(child),
        tasks::Phase::Closing(_) | tasks::Phase::Ended(_) => None,
    }
}

pub fn keep_refused_answer(
    core: &jig_domain_core::Core,
    wall: Wall,
    task: u64,
    relayed: &change::Relayed,
    open: &mut [change::Open],
) -> Option<StepNotice> {
    let tasks = &core.tasks;
    let first = open.first_mut()?;
    let offered = tasks.procedure_offered(task)?;
    let row = tasks.task(task)?;
    for word in &row.inbox {
        if word.number <= offered
            && let Some(answer) = answer_word(first, row.requester, word)
        {
            let mut dependency = None;
            for act in &relayed.acts {
                if let change::RelayAct::Held { blocked, .. } = act {
                    dependency = blocked.dependency;
                    break;
                }
            }
            let blocked = change::Blocked { dependency, since: wall };
            first.stands =
                change::Stands::Held { answer: answer.words.into(), question: answer.question, blocked: Some(blocked) };
            return match row.requester {
                tasks::Party::Task(target) => Some(held_notice(target, answer.question, blocked)),
                tasks::Party::Person(_) | tasks::Party::Deployment { .. } => None,
            };
        }
    }
    None
}

#[must_use]
pub fn answer_word<'a>(
    open: &change::Open,
    requester: tasks::Party,
    word: &'a tasks::Word,
) -> Option<change::RelayAnswer<'a>> {
    if open.stands != change::Stands::Asked {
        return None;
    }
    if let Some(person_task) = open.person {
        if word.from != tasks::Party::Task(person_task) {
            return None;
        }
        let result = word.kind.result()?;
        let words = if let tasks::ResultKind::Report { .. } = result {
            &word.words
        } else {
            b"The change's person gave no answer.".as_slice()
        };
        // No question credit was made on the change, so there is no held-answer notice to deliver.
        return Some(change::RelayAnswer { question: 0, words });
    }
    // Jig admitted the answer against this relay's one question credit, including a moved credit.
    if word.from == requester
        && let tasks::MessageKind::Answer { question } = word.kind
    {
        return Some(change::RelayAnswer { question, words: &word.words });
    }
    None
}

#[derive(Debug)]
pub struct Inbox<'a> {
    pub replies: Box<[change::Reply]>,
    pub asked: List<change::Asked<'a>>,
    pub answer: Option<change::RelayAnswer<'a>>,
    pub amended: List<&'a [u8]>,
    pub words: List<change::Waiting>,
}

#[must_use]
pub fn take<'a>(
    row: &'a tasks::TaskRecord,
    offered: u64,
    questions: &change::Questions,
    delegate: Option<(u64, change::Delegate)>,
    producer: Option<u64>,
    bound: u32,
) -> Inbox<'a> {
    let mut asked = List::with_capacity(u32::try_from(change::QUESTIONS_OPEN).expect("question bound fits u32"));
    let mut answer = None;
    let mut amended = List::uncapped();
    let mut words = List::uncapped();
    let mut replies = List::uncapped();
    for reply in &questions.replies {
        replies.push(reply.clone()).expect("retained replies");
    }
    for word in &row.inbox {
        if word.number > offered {
            continue;
        }
        if questions.route != change::Route::None
            && answer.is_none()
            && let Some(open) = questions.open.first()
            && let Some(reply) = answer_word(open, row.requester, word)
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
        // Fallback feedback and the other relayed messages are for tasks only.
        let tasks::Party::Task(target) = word.from else { continue };
        if questions.route != change::Route::None
            && word.kind == tasks::MessageKind::Question
            && asking_delegate(delegate.as_ref(), target)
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
            answer_refusal(row.number, question, open)
        } else {
            if row.requester != word.from && !row.delegates.contains(&target) && !row.references.contains(&target) {
                continue;
            }
            if word.kind == tasks::MessageKind::Words
                && questions.route != change::Route::None
                && asking_delegate(delegate.as_ref(), target)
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

pub fn send_replies(replies: &[change::Reply], messages: &mut List<Op>, bound: u32) -> usize {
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

fn open_to<'a>(row: &tasks::TaskRecord, questions: &'a change::Questions, from: u64) -> Option<(u64, &'a [u8])> {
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
pub fn refused_answer(
    forge: &forge::Domain,
    core: &jig_domain_core::Core,
    from: u64,
    target: u64,
    named: u64,
    bound: u32,
) -> Option<Box<[u8]>> {
    let tasks = &core.tasks;
    let open = if let Some(change) = forge.change(target) {
        match tasks.task(target) {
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

/// What an agent hears of its words to its own change: its report goes in `finish`
/// (temper/docs/design/domain/forge/change/questions.md, 1).
const REPORT_IN_FINISH: &[u8] =
    b"Your report goes in finish; this change takes no words. To ask: message target=this change, form=question.";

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
pub fn continuing_asker(
    forge: &forge::Domain,
    core: &jig_domain_core::Core,
    task: u64,
    kind: change::Delegate,
) -> bool {
    let tasks = &core.tasks;
    let Some(row) = forge.change(task) else { return false };
    let Some((child, ref current)) = row.delegate else { return false };
    if kind != *current {
        return false;
    }
    let live = match tasks.task(child) {
        Some(row) => match row.phase {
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
