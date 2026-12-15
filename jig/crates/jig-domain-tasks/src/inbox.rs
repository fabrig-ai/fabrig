//! Bounded task messages and atomic turn reads (domain/tasks/inbox.md, section 1).
use crate::domain::{Domain, publish, record, task_mut};
use crate::notice_room::Change as NoticeChange;
use crate::{
    Hint, Limits, MessageFamily, MessageKind, NewsClass, Party, Phase, QuestionCredit, Refusal, Request, Spoken, Word,
};
use alloc::boxed::Box;
use skein_lib::{Env, List, Queue, ReplyTo};

/// The three ways a whole message enters a bounded inbox (domain/tasks/inbox.md, 1).
#[derive(Clone, Copy)]
pub(crate) enum Admission {
    /// The sender may be refused before its decision is committed.
    Refusable,
    /// Its sender already kept one slot and its maximum bytes.
    RoomKept,
    /// A subscription or amendment replaces its earlier unread hint, unless
    /// the connector requested a separate entry and the inbox has room.
    Merged,
}

pub(crate) struct Prepared {
    pub previous: Option<u64>,
    pub word: Word,
    /// Admission before unread hint merging changes its time, kind or hit count.
    pub activity_word: Word,
    pub inbox: Box<[Word]>,
}

/// A person's words count in this inbox but are neither offered nor taken by an executor.
pub(crate) fn held_words(executor: crate::Executor, requester: Party, word: &Word) -> bool {
    word.kind == MessageKind::Words && (matches_person(executor) || is_person(requester) && passed_to_person(word))
}

fn matches_person(executor: crate::Executor) -> bool {
    match executor {
        crate::Executor::Person(_) => true,
        crate::Executor::Agent { .. } | crate::Executor::Procedure { .. } | crate::Executor::Job { .. } => false,
    }
}

fn passed_to_person(word: &Word) -> bool {
    if let Some(passed) = word.passed { passed.requester } else { false }
}

pub(crate) fn silent(executor: crate::Executor, requester: Party, word: &Word) -> bool {
    held_words(executor, requester, word) || (word.kind == MessageKind::Question && passed_to_person(word))
}

fn merge_key(kind: &MessageKind) -> Option<(u8, u64)> {
    match kind {
        MessageKind::Notice { subscription, .. }
        | MessageKind::Timer { subscription }
        | MessageKind::News { subscription, .. } => Some((1, *subscription)),
        MessageKind::Amendment { .. } => Some((0, 0)),
        MessageKind::Met { .. } | MessageKind::NothingAwaited => Some((2, 0)),
        MessageKind::QuestionOwed => Some((3, 0)),
        MessageKind::Cadence { .. } => Some((4, 0)),
        MessageKind::FinishRequested { .. }
        | MessageKind::EffectNotMade { .. }
        | MessageKind::Words
        | MessageKind::Question
        | MessageKind::QuestionAnswered { .. }
        | MessageKind::DeferralMet { .. }
        | MessageKind::Holding
        | MessageKind::HoldingReminder
        | MessageKind::HoldingMet
        | MessageKind::QuestionReminder { .. }
        | MessageKind::PassedQuestion { .. }
        | MessageKind::PassedAnswer { .. }
        | MessageKind::QuestionEnded { .. }
        | MessageKind::Answer { .. }
        | MessageKind::Proposal { .. }
        | MessageKind::Escalation { .. }
        | MessageKind::SettingsDecision { .. }
        | MessageKind::ProposalDecision { .. }
        | MessageKind::PersonStalled { .. }
        | MessageKind::Result(_) => None,
    }
}

/// Build one admitted inbox update before its owner commits any state. A
/// reserved or merged message is never refused after its sender committed.
pub(crate) fn prepare(
    domain: &Domain,
    limits: &Limits,
    number: u64,
    word: Word,
    admission: Admission,
) -> Option<Prepared> {
    prepare_staged(domain, &crate::compound::Staged::new(0), limits, number, word, admission)
}

pub(crate) fn prepare_staged(
    domain: &Domain,
    staged: &crate::compound::Staged,
    limits: &Limits,
    number: u64,
    mut word: Word,
    admission: Admission,
) -> Option<Prepared> {
    let task = staged.record(domain, number)?;
    if word.number == 0 || word.number <= task.last_message {
        return None;
    }
    match admission {
        Admission::Refusable => {
            let mut notices = 0_u32;
            if word.kind == MessageKind::Question {
                notices = u32::from(is_person(task.requester))
                    .checked_add(u32::from(procedure_credit(domain, &word).is_some()))?;
            }
            let notice_bytes = skein_lib::length::usize_of(notices).checked_mul(crate::ANSWER_NOTICE_BYTES)?;
            let bytes = word.words.len().checked_add(notice_bytes)?;
            let mut unanswered = 0_usize;
            for line in &task.question_lines {
                if line.answer.is_none() {
                    unanswered = unanswered.checked_add(1).expect("bounded question positions");
                }
            }
            if (word.kind == MessageKind::Question && unanswered >= skein_lib::length::usize_of(limits.inbox_messages))
                || !room_staged(domain, staged, limits, number, notices.checked_add(1)?, bytes)
            {
                return None;
            }
        }
        Admission::Merged if word.each => {
            word.each = room_staged(domain, staged, limits, number, 1, word.words.len());
        }
        Admission::RoomKept | Admission::Merged => {}
    }
    let activity_word = word.clone();
    let previous = if task.last_message == 0 { None } else { Some(task.last_message) };
    let key = match admission {
        Admission::Merged if !word.each => merge_key(&word.kind),
        Admission::Merged | Admission::Refusable | Admission::RoomKept => None,
    };
    let mut inbox = List::with_capacity(limits.inbox_messages.saturating_add(3));
    for old in task.inbox {
        if !old.each
            && key.is_some()
            && key == merge_key(&old.kind)
            && !match &task.grace {
                Some(grace) => grace.message == old.number,
                None => false,
            }
        {
            // The hint offered to a procedure belongs to that step. A later
            // hint stays unread and begins a fresh batch after its fence.
            match domain.procedure_offered(number) {
                Some(offered) if old.number <= offered => continue,
                Some(_) | None => {}
            }
            word.at = old.at;
            word.hits = old.hits.saturating_add(1);
            word.eligible = old.eligible;
            // A later quiet hint cannot erase an earlier unread wake.
            match crate::message_family(&old.kind) {
                MessageFamily::Hint(Hint::News { subscription, class: NewsClass::Wakes }) => {
                    word.kind = MessageKind::News { subscription, class: NewsClass::Wakes };
                }
                MessageFamily::Hint(
                    Hint::News { class: NewsClass::Kept | NewsClass::Dropped, .. }
                    | Hint::Notice { .. }
                    | Hint::Timer { .. }
                    | Hint::Cadence,
                )
                | MessageFamily::Spoken(_)
                | MessageFamily::Slot(_)
                | MessageFamily::Separate(_)
                | MessageFamily::Result
                | MessageFamily::Virtual => {}
            }
        } else {
            inbox.push(old.clone()).expect("admitted inbox subset");
        }
    }
    // For a person, the question line and the asker's credit are the delivery.
    if word.kind != MessageKind::Question || !passed_to_person(&word) {
        inbox.push(word.clone()).expect("admitted inbox room");
    }
    Some(Prepared { previous, word, activity_word, inbox: inbox.into_boxed() })
}

impl Domain {
    /// Whether a news hint would repeat the waiting message in its merged slot.
    #[must_use]
    pub fn repeated_news(&self, limits: &Limits, task: u64, word: &Word) -> bool {
        let Some(row) = record(self, task) else { return false };
        if let MessageKind::News { .. } = word.kind {
            if word.each && room(self, limits, task, 1, word.words.len()) {
                return false;
            }
            let in_step = self.procedure_offered(task);
            for old in &row.inbox {
                if !old.each && Some(old.number) > in_step && old.kind == word.kind && old.words == word.words {
                    return true;
                }
            }
        }
        false
    }
}

/// Account for messages already waiting and the result credit reserved for
/// every live direct delegate (domain/tasks/inbox.md, section 1).
pub(crate) fn room(domain: &Domain, limits: &Limits, task: u64, count: u32, bytes: usize) -> bool {
    room_staged(domain, &crate::compound::Staged::new(0), limits, task, count, bytes)
}

pub(crate) fn room_staged(
    domain: &Domain,
    staged: &crate::compound::Staged,
    limits: &Limits,
    task: u64,
    count: u32,
    bytes: usize,
) -> bool {
    room_after_disarming(domain, staged, limits, task, count, bytes, None)
}

pub(crate) fn room_replacing_subscription(
    domain: &Domain,
    limits: &Limits,
    task: u64,
    count: u32,
    bytes: usize,
    replacing: Option<u64>,
) -> bool {
    room_after_disarming(domain, &crate::compound::Staged::new(0), limits, task, count, bytes, replacing)
}

fn room_after_disarming(
    domain: &Domain,
    staged: &crate::compound::Staged,
    limits: &Limits,
    task: u64,
    count: u32,
    bytes: usize,
    replacing: Option<u64>,
) -> bool {
    let Some(record) = staged.record(domain, task) else {
        return false;
    };
    let mut stall_credits = 0_usize;
    let mut delegates = 0_usize;
    for child in &record.delegates {
        if staged.detached(*child) {
            continue;
        }
        delegates = delegates.checked_add(1).expect("delegate bound");
        if staged.delegate_credit(domain, *child) {
            stall_credits = stall_credits.checked_add(1).expect("bounded person delegates");
        }
    }
    let Some(reserved) = delegates.checked_add(stall_credits) else { return false };
    let Some(reserved) = reserved.checked_add(record.questions.len()) else { return false };
    let Some(waiting) = waiting_room(record.inbox, record.unrecorded(), bytes, replacing) else { return false };
    let owed_credit = record.spec.asks && !record.asked_requester && !waiting.reminder;
    let Some(reserved) = reserved.checked_add(usize::from(owed_credit)) else { return false };
    let Some(received) = received_credits(record.requester, &record.question_lines, &record.questions)
        .checked_add(record.notice_credits.len())
    else {
        return false;
    };
    let Some(reserved) = reserved.checked_add(received) else { return false };
    let Some(reserved) = reserved.checked_add(usize::from(record.proposal.is_some())) else { return false };
    let Some((subscription_count, subscription_bytes)) =
        crate::subscriptions::credit_replacing(&record, limits, replacing)
    else {
        return false;
    };
    let Some(total_count) = record.inbox.len().checked_add(record.unrecorded().len()) else { return false };
    let Some(total_count) = total_count.checked_add(reserved) else {
        return false;
    };
    let total_count = total_count.saturating_sub(waiting.extra_count).saturating_sub(waiting.disarmed);
    let cadence_count = crate::cadence::credit(record.cadence, record.inbox);
    let Some(total_count) = total_count.checked_add(subscription_count) else { return false };
    let Some(total_count) = total_count.checked_add(cadence_count) else { return false };
    let Some(total_count) = total_count.checked_add(skein_lib::length::usize_of(count)) else {
        return false;
    };
    let Some(result_bytes) = delegates.checked_mul(skein_lib::length::usize_of(limits.result_bytes)) else {
        return false;
    };
    let Some(answer_bytes) = record.questions.len().checked_mul(skein_lib::length::usize_of(limits.message_bytes))
    else {
        return false;
    };
    let Some(notice_bytes) = received.checked_mul(crate::questions::ANSWER_NOTICE_BYTES) else { return false };
    let Some(total_bytes) = waiting.bytes.checked_add(notice_bytes) else { return false };
    let total_bytes = total_bytes.checked_sub(waiting.extra_bytes).expect("separate slots included");
    let Some(total_bytes) = total_bytes.checked_add(if owed_credit { crate::questions::OWED_WORDS.len() } else { 0 })
    else {
        return false;
    };
    let Some(total_bytes) = total_bytes.checked_add(result_bytes) else { return false };
    let Some(total_bytes) = total_bytes.checked_add(answer_bytes) else {
        return false;
    };
    let proposal_bytes = if record.proposal.is_some() { skein_lib::length::usize_of(limits.message_bytes) } else { 0 };
    let Some(total_bytes) = total_bytes.checked_add(proposal_bytes) else { return false };
    let Some(total_bytes) = total_bytes.checked_add(subscription_bytes) else { return false };
    total_count <= skein_lib::length::usize_of(limits.inbox_messages)
        && total_bytes <= skein_lib::length::usize_of(limits.inbox_bytes)
}

struct WaitingRoom {
    bytes: usize,
    extra_count: usize,
    extra_bytes: usize,
    reminder: bool,
    disarmed: usize,
}

fn waiting_room(
    inbox: &[Word],
    unrecorded: &[crate::KeptMessage],
    bytes: usize,
    replacing: Option<u64>,
) -> Option<WaitingRoom> {
    let mut used = WaitingRoom { bytes, extra_count: 0, extra_bytes: 0, reminder: false, disarmed: 0 };
    // Amendment, grace and Met each have a separately priced slot. A notice
    // that the task may go on cannot consume a sender's room (domain/tasks/inbox.md, 1).
    for word in inbox {
        if replacing.is_some() && crate::subscriptions::hint_of(&word.kind) == replacing {
            used.disarmed = used.disarmed.checked_add(1)?;
            continue;
        }
        used.bytes = used.bytes.checked_add(crate::word_payload_bytes(word)?)?;
        match crate::message_family(&word.kind) {
            MessageFamily::Separate(_) => {
                used.extra_count = used.extra_count.checked_add(1).expect("bounded merged slots");
                used.extra_bytes = used.extra_bytes.checked_add(word.words.len()).expect("bounded amendment bytes");
            }
            MessageFamily::Slot(_)
            | MessageFamily::Spoken(_)
            | MessageFamily::Hint(_)
            | MessageFamily::Result
            | MessageFamily::Virtual => {}
        }
        used.reminder |= word.kind == MessageKind::QuestionOwed;
    }
    for message in unrecorded {
        used.bytes = used.bytes.checked_add(crate::word_payload_bytes(&message.word)?)?;
    }
    Some(used)
}

pub(crate) fn message(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    project: u32,
    operation: crate::Message,
    authorized: bool,
    out: &mut Queue<Request>,
) {
    match check_message(domain, &crate::compound::Staged::new(0), env, project, operation, authorized) {
        Ok(plan) => {
            let (task, word) = apply_message(domain, env, plan, out);
            out.push(Request::Sent { reply_to: to, task, word });
        }
        Err(problem) => crate::capacity::refused(domain, env, to, *problem, out),
    }
}

pub(crate) struct MessagePlan {
    pub(crate) number: u64,
    pub(crate) prepared: Prepared,
    pub(crate) answer: Option<Answering>,
    pub(crate) asked_by: Option<u64>,
    pub(crate) notice: Option<NoticeChange>,
    pub(crate) answering_person: Option<u64>,
    pub(crate) relays: Option<jig_domain_contract::procedures::RelayedQuestion>,
}

#[derive(Clone, Copy)]
pub(crate) struct Answering {
    pub(crate) question: u64,
    pub(crate) by: crate::QuestionAnswerer,
    pub(crate) notice: bool,
}

pub(crate) fn check_message(
    domain: &Domain,
    staged: &crate::compound::Staged,
    env: &Env<Limits>,
    project: u32,
    operation: crate::Message,
    authorized: bool,
) -> Result<MessagePlan, Box<crate::Problem>> {
    check(domain, staged, env, project, operation, if authorized { Access::Authorized } else { Access::Normal })
}

/// Only the fenced procedure admission may present a kept notice credit.
pub(crate) fn check_notice(
    domain: &Domain,
    staged: &crate::compound::Staged,
    env: &Env<Limits>,
    project: u32,
    operation: crate::Message,
    credit: crate::NoticeCredit,
) -> Result<MessagePlan, Box<crate::Problem>> {
    let kept = match staged.record(domain, operation.task) {
        Some(row) => row.notice_credits.contains(&credit),
        None => false,
    };
    check(domain, staged, env, project, operation, if kept { Access::KeptNotice(credit) } else { Access::Normal })
}

#[derive(Clone, Copy)]
enum Access {
    Normal,
    Authorized,
    KeptNotice(crate::NoticeCredit),
}

#[expect(clippy::too_many_lines, reason = "one inbox entrance preflights message and answer credits before mutation")]
fn check(
    domain: &Domain,
    staged: &crate::compound::Staged,
    env: &Env<Limits>,
    project: u32,
    operation: crate::Message,
    access: Access,
) -> Result<MessagePlan, Box<crate::Problem>> {
    let crate::Message { task: number, mut word } = operation;
    if !domain.ready() {
        return Err(Box::new(crate::Problem {
            task: Some(number),
            why: Refusal::NotReady,
            blocked_by: None,
            recipe: None,
            capacity: None,
            deferral: None,
        }));
    }
    let Some(task) = staged.record(domain, number) else {
        return Err(Box::new(crate::Problem {
            task: Some(number),
            why: Refusal::Unknown,
            blocked_by: None,
            recipe: None,
            capacity: None,
            deferral: None,
        }));
    };
    let (authorized, kept) = match access {
        Access::Normal => (false, None),
        Access::Authorized => (true, None),
        Access::KeptNotice(credit) => (false, Some(credit)),
    };
    let task_answer = match (&word.kind, word.from) {
        (MessageKind::Answer { question }, Party::Task(source)) if task.project == project => {
            let mut admitted = false;
            for credit in &task.questions {
                if credit.number == *question {
                    let ticket = credit.ticket(number);
                    admitted = ticket.task_may_answer(source);
                    if !admitted && ticket.asked == source && is_person(credit.answerer) {
                        return Err(Box::new(crate::Problem::new(
                            Some(number),
                            Refusal::PersonAnswers { question: *question },
                        )));
                    }
                    break;
                }
            }
            if !admitted && let Some(why) = domain.late_task_answer(number, source, *question) {
                return Err(Box::new(crate::Problem::new(Some(number), why)));
            }
            admitted
        }
        _ => false,
    };
    let requester = match word.from {
        Party::Person(person) => task.requester == Party::Person(person) || authorized && person != 0,
        Party::Task(source) => {
            let addressed = match word.passed {
                Some(passed) => passed.task,
                None => number,
            };
            kept.is_some() || task_answer || crate::refs::allows(domain, source, addressed)
        }
        Party::Deployment { .. } => false,
    };
    let spoken = match crate::message_family(&word.kind) {
        MessageFamily::Spoken(spoken) if task.project == project && requester => spoken,
        MessageFamily::Spoken(_) => {
            let why = match word.from {
                Party::Task(_) => Refusal::Reference,
                Party::Person(_) | Party::Deployment { .. } => Refusal::State,
            };
            return Err(Box::new(crate::Problem::new(Some(number), why)));
        }
        MessageFamily::Hint(_)
        | MessageFamily::Slot(_)
        | MessageFamily::Separate(_)
        | MessageFamily::Result
        | MessageFamily::Virtual => {
            return Err(Box::new(crate::Problem {
                task: Some(number),
                why: Refusal::State,
                blocked_by: None,
                recipe: None,
                capacity: None,
                deferral: None,
            }));
        }
    };
    if crate::batch::matches_job(task.executor) && !silent(task.executor, task.requester, &word) {
        let why = match spoken {
            Spoken::Words => Refusal::Unread { question: false },
            Spoken::Question => Refusal::Unread { question: true },
            Spoken::Answer { .. } => Refusal::Executor,
        };
        return Err(Box::new(crate::Problem::new(Some(number), why)));
    }
    let available = match task.phase {
        Phase::Active(_) | Phase::Waiting | Phase::Held { was: crate::Was::Waiting | crate::Was::Active(_), .. } => {
            true
        }
        Phase::Closing(_) | Phase::Held { was: crate::Was::Closing(_), .. } | Phase::Ended(_) => false,
    };
    let person_waiting = match word.from {
        Party::Person(_) => match task.phase {
            Phase::Active(_) | Phase::Held { was: crate::Was::Active(_), .. } => false,
            Phase::Waiting
            | Phase::Closing(_)
            | Phase::Held { was: crate::Was::Waiting | crate::Was::Closing(_), .. }
            | Phase::Ended(_) => true,
        },
        Party::Task(_) | Party::Deployment { .. } => false,
    };
    if !available || person_waiting {
        return Err(Box::new(crate::Problem {
            task: Some(number),
            why: Refusal::State,
            blocked_by: None,
            recipe: None,
            capacity: None,
            deferral: None,
        }));
    }
    let word_bound =
        if kept.is_some() { crate::ANSWER_NOTICE_BYTES } else { skein_lib::length::usize_of(env.limits.message_bytes) };
    if word.number == 0 || word.number <= task.last_message || word.words.is_empty() || word.words.len() > word_bound {
        return Err(Box::new(crate::Problem {
            task: Some(number),
            why: Refusal::Read,
            blocked_by: None,
            recipe: None,
            capacity: None,
            deferral: None,
        }));
    }
    let answer = match spoken {
        Spoken::Words | Spoken::Question => None,
        Spoken::Answer { question } => {
            let valid = match word.from {
                Party::Task(_) => task_answer,
                Party::Person(person) => {
                    let mut found = false;
                    if task.requester == Party::Person(person) {
                        for line in &task.question_lines {
                            if line.message == question && line.answer.is_none() {
                                found = true;
                            }
                        }
                        if staged.answered_question(number, question) {
                            found = false;
                        }
                    }
                    found
                }
                Party::Deployment { .. } => false,
            };
            if !valid {
                return Err(Box::new(crate::Problem {
                    task: Some(number),
                    why: Refusal::Reference,
                    blocked_by: None,
                    recipe: None,
                    capacity: None,
                    deferral: None,
                }));
            }
            match word.from {
                Party::Task(task) => {
                    Some(Answering { question, by: crate::QuestionAnswerer::Task(task), notice: true })
                }
                Party::Person(person) => {
                    let mut direct = None;
                    for credit in &task.questions {
                        if credit.number == question && credit.answerer == Party::Person(person) {
                            direct = Some(Answering {
                                question,
                                by: crate::QuestionAnswerer::Person(person),
                                notice: false,
                            });
                        }
                    }
                    direct
                }
                Party::Deployment { .. } => None,
            }
        }
    };
    if let Some(Answering { question, .. }) = answer {
        word.eligible = false;
        for credit in &task.questions {
            if credit.number == question {
                let addressed = credit.addressed();
                if credit.passed.is_some() {
                    word.from = addressed;
                }
                word.eligible = addressed == task.requester;
            }
        }
    }
    let admission = if answer.is_some() || kept.is_some() { Admission::RoomKept } else { Admission::Refusable };
    let capacity = crate::Capacity {
        project: Some(project),
        by: word.from,
        action: crate::CapacityAction::Message { task: number, number: word.number },
        cause: crate::capacity::inbox(number, &env.limits),
    };
    let Some(prepared) = prepare_staged(domain, staged, &env.limits, number, word, admission) else {
        return Err(Box::new(crate::Problem {
            task: Some(number),
            why: Refusal::Busy,
            blocked_by: None,
            recipe: None,
            capacity: Some(capacity),
            deferral: None,
        }));
    };
    let asked_by = if prepared.word.kind == MessageKind::Question {
        let source = match prepared.word.from {
            Party::Task(source) => source,
            Party::Person(_) | Party::Deployment { .. } => {
                return Err(Box::new(crate::Problem {
                    task: Some(number),
                    why: Refusal::Reference,
                    blocked_by: None,
                    recipe: None,
                    capacity: None,
                    deferral: None,
                }));
            }
        };
        if !room_staged(domain, staged, &env.limits, source, 1, skein_lib::length::usize_of(env.limits.message_bytes)) {
            return Err(Box::new(crate::Problem {
                task: Some(source),
                why: Refusal::Busy,
                blocked_by: None,
                capacity: Some(crate::Capacity { cause: crate::capacity::inbox(source, &env.limits), ..capacity }),
                deferral: None,
                recipe: None,
            }));
        }
        Some(source)
    } else {
        None
    };
    let notice = match kept {
        Some(credit) => Some(NoticeChange::Spend(credit)),
        None => match procedure_credit(domain, &prepared.word) {
            Some(credit) => Some(NoticeChange::Keep(credit)),
            None => None,
        },
    };
    Ok(MessagePlan { number, prepared, answer, asked_by, notice, answering_person: None, relays: None })
}

pub(crate) fn apply_message(
    domain: &mut Domain,
    env: &Env<Limits>,
    plan: MessagePlan,
    out: &mut Queue<Request>,
) -> (u64, Word) {
    let MessagePlan { number, prepared, answer, asked_by, notice, answering_person, relays } = plan;
    let task = task_mut(domain, number).expect("admitted task still live");
    task.record.last_activity = env.wall;
    task.record.last_message = prepared.word.number;
    task.record.inbox = prepared.inbox;
    if let Some(change) = notice {
        crate::notice_room::update(&mut task.record, &env.limits, change);
    }
    if let Party::Person(sender) = prepared.word.from
        && prepared.word.kind == MessageKind::Words
    {
        let snippet = crate::timeline::prefix(&prepared.word.words, crate::timeline::SNIPPET_BYTES);
        crate::timeline::own(
            &mut task.record,
            env.wall,
            crate::timeline::TimelineKind::Words { sender, snippet: Some(snippet) },
            out,
        );
    }
    crate::activity::message(&mut task.record, &prepared.activity_word, env.limits.inbox_messages, out);
    if let Some(answer) = answer {
        let mut selected = None;
        let mut credits = List::with_capacity(env.limits.inbox_messages);
        for credit in &task.record.questions {
            if credit.number == answer.question {
                selected = Some(credit.clone());
            } else {
                credits.push(credit.clone()).expect("credit subset bounded");
            }
        }
        task.record.questions = credits.into_boxed();
        let heard = crate::AnswerLine { task: number, position: task.record.activity };
        let selected = selected.expect("admitted answer has its credit");
        crate::context::messaged(domain, number, &prepared.word, out);
        crate::questions::settle(domain, env, &selected, answer, heard, &prepared.word, out);
    } else {
        crate::context::messaged(domain, number, &prepared.word, out);
    }
    publish(domain, env, number, out);
    if let Some(source) = asked_by {
        let credit = question_credit(domain, source, number, &prepared.word, answering_person);
        let source_row = task_mut(domain, source).expect("referenced questioner remains live");
        source_row.record.asked_requester |= source_row.record.requester == credit.addressed();
        crate::activity::append(
            &mut source_row.record,
            prepared.activity_word.at,
            crate::Line::Words {
                message: prepared.activity_word.number,
                by: prepared.activity_word.from,
                kind: MessageKind::Question,
                words: prepared.activity_word.words.clone(),
            },
            out,
        );
        assert!(source_row.record.activity == credit.line, "credit names its owner's question activity");
        let mut credits = List::with_capacity(env.limits.inbox_messages);
        for credit in &source_row.record.questions {
            credits.push(credit.clone()).expect("question credits bounded");
        }
        credits.push(credit).expect("answer room reserved");
        source_row.record.questions = credits.into_boxed();
        let kept = crate::run::ends::kept(domain, source);
        let row = &mut task_mut(domain, source).expect("referenced questioner remains live").record;
        row.phase = kept.amended(row.executor(), row.phase.clone());
        if let Some(relays) = relays {
            domain.link_question(
                source,
                relays.asker,
                relays.question,
                crate::AskedAbove::Question(prepared.word.number),
            );
        }
        publish(domain, env, source, out);
    }
    if asked_by.is_none() || !crate::questions::closing::arrival(domain, number) {
        crate::wake::after_message(domain, env, number, prepared.previous, prepared.word.clone(), out);
    }
    (number, prepared.word)
}

/// Root's same-decision result handoff after a delegate settled. Its reserved
/// inbox credit cannot be consumed by ordinary words.
pub(crate) fn delegate_result(
    domain: &mut Domain,
    env: &Env<Limits>,
    number: u64,
    word: Word,
    wake: bool,
    out: &mut Queue<Request>,
) {
    let Some(task) = record(domain, number) else {
        return;
    };
    if word.kind.result().is_none() {
        return;
    }
    let Some(payload_bytes) = crate::word_payload_bytes(&word) else { return };
    if !match word.from {
        Party::Task(_) => true,
        Party::Person(_) | Party::Deployment { .. } => false,
    } || word.number == 0
        || word.number <= task.last_message
        || payload_bytes > skein_lib::length::usize_of(env.limits.result_bytes)
        || !crate::run::raised_fits(word.raised(), env.limits.result_bytes, &env.limits)
        || !room(domain, &env.limits, number, 1, payload_bytes)
    {
        return;
    }
    let prepared = prepare(domain, &env.limits, number, word, Admission::RoomKept)
        .expect("committed delegate result keeps a slot");
    let task = task_mut(domain, number).expect("requester remains live");
    task.record.last_activity = env.wall;
    task.record.last_message = prepared.word.number;
    task.record.inbox = prepared.inbox;
    crate::activity::message(&mut task.record, &prepared.activity_word, env.limits.inbox_messages, out);
    if crate::gathering::executor(task.record.executor()) {
        let mut kept = List::with_capacity(env.limits.inbox_messages);
        for word in &task.record.inbox {
            if word.number != prepared.word.number {
                kept.push(word.clone()).expect("inbox subset fits");
            }
        }
        task.record.inbox = kept.into_boxed();
        publish(domain, env, number, out);
        return;
    }
    publish(domain, env, number, out);
    crate::context::messaged(domain, number, &prepared.word, out);
    if wake {
        crate::wake::after_message(domain, env, number, prepared.previous, prepared.word, out);
    } else {
        crate::closer::ask(domain, number, out);
    }
}

/// Root-authenticated proposal decision consumes the pending proposal's
/// reserved inbox slot and wakes or relays the proposer after commitment.
pub(crate) fn proposal_decision(
    domain: &mut Domain,
    env: &Env<Limits>,
    number: u64,
    word: Word,
    out: &mut Queue<Request>,
) {
    let old = record(domain, number).expect("proposal's live proposer");
    assert!(old.proposal.is_none() && word.number > old.last_message, "decision follows proposal and is fresh");
    assert!(room(domain, &env.limits, number, 1, word.words.len()), "reserved proposal slot remains");
    let prepared = prepare(domain, &env.limits, number, word, Admission::RoomKept)
        .expect("committed proposal decision keeps a slot");
    let task = task_mut(domain, number).expect("proposal's live proposer");
    task.record.last_activity = env.wall;
    task.record.last_message = prepared.word.number;
    task.record.inbox = prepared.inbox;
    crate::activity::message(&mut task.record, &prepared.activity_word, env.limits.inbox_messages, out);
    publish(domain, env, number, out);
    crate::wake::received(domain, env, number, prepared.previous, prepared.word, out);
}

/// Physical words and virtual decisions offered to this task share entry names.
fn entry(domain: &Domain, task: u64, number: u64) -> bool {
    let task_record = record(domain, task).expect("entry recipient live");
    for holding in task_record.connector_holdings() {
        if holding.has_entry(number) {
            return true;
        }
    }
    for message in task_record.unrecorded() {
        if message.has_entry(number) {
            return true;
        }
    }
    for word in &task_record.inbox {
        if word.number == number && !held_words(task_record.executor(), task_record.requester, word) {
            return true;
        }
    }
    if crate::decision_holdings::has_entry(domain, task, number) {
        return true;
    }
    for word in crate::questions::waiting_for(domain, task) {
        if word.number == number {
            return true;
        }
    }
    false
}

pub(crate) fn readable(domain: &Domain, task: u64, read: Option<u64>, outstanding: &[u64]) -> bool {
    match read {
        None => true,
        Some(number) => number != 0 && (outstanding.contains(&number) || entry(domain, task, number)),
    }
}

pub(crate) fn valid_refusals(domain: &Domain, task: u64, offered: Option<u64>, refusals: &[u64]) -> bool {
    for number in refusals {
        if offered.is_none() || Some(*number) > offered || !entry(domain, task, *number) {
            return false;
        }
    }
    true
}

pub(crate) fn keep_refusals(domain: &mut Domain, task: u64, refused: &[u64]) {
    let old = record(domain, task).expect("refusal recipient live");
    let Some(agent) = old.agent() else { return };
    if agent.refused.is_empty() && refused.is_empty() {
        return;
    }
    let capacity = agent.refused.len().checked_add(refused.len()).expect("bounded refusal names");
    let mut names = List::with_capacity(u32::try_from(capacity).expect("bounded refusals"));
    for candidates in [&*agent.refused, refused] {
        for &number in candidates {
            if !names.as_slice().contains(&number) && entry(domain, task, number) {
                names.push(number).expect("refused subset fits");
            }
        }
    }
    let mut names = names.into_boxed();
    names.sort_unstable();
    task_mut(domain, task).expect("refusal recipient live").record.agent_mut().expect("agent recipient").refused =
        names;
}

/// A run consumes its exact offers; a procedure offers its whole fenced prefix
/// (jig/docs/design/domain/tasks/inbox.md, 1).
pub(crate) fn take(
    task: &mut crate::TaskRecord,
    read: Option<u64>,
    outstanding: Option<&[u64]>,
    receipt_for_kept: Option<crate::Heard>,
) {
    if let Some(number) = read {
        let mut kept = List::with_capacity(u32::try_from(task.inbox.len()).expect("bounded inbox count"));
        let mut unrecorded = skein_lib::Map::uncapped();
        if let Some(agent) = task.agent_mut() {
            for message in core::mem::replace(&mut agent.unrecorded, Box::new([])) {
                unrecorded.insert(message.word.number, message).expect("bounded unrecorded messages");
            }
        }
        for word in core::mem::replace(&mut task.inbox, Box::new([])) {
            if held_words(task.executor(), task.requester, &word)
                || !fence_takes(word.number, number, outstanding, task.refused())
            {
                kept.push(word).expect("retained subset fits");
            } else if let Some(receipt) = receipt_for_kept
                && crate::words::keep_after_read(task, &word)
            {
                let number = word.number;
                let message = crate::KeptMessage::new(word, receipt);
                unrecorded.insert(number, message).expect("kept message uses its inbox slot");
            }
        }
        let mut ordered = List::with_capacity(unrecorded.len());
        for _ in 0..unrecorded.len() {
            let (&number, _) = unrecorded.first().expect("counted kept messages");
            let message = unrecorded.remove(&number).expect("first kept message exists");
            ordered.push(message).expect("kept messages counted");
        }
        if let Some(agent) = task.agent_mut() {
            agent.unrecorded = ordered.into_boxed();
        }
        task.inbox = kept.into_boxed();
        let refused = match &task.part {
            crate::ExecutorPart::Agent(agent) => &*agent.refused,
            crate::ExecutorPart::Job(_) | crate::ExecutorPart::Person(_) | crate::ExecutorPart::Procedure(_) => &[],
        };
        for line in &mut task.question_lines {
            if let Some(resolution) = &mut line.resolution
                && let Some(notice) = &resolution.notice
                && fence_takes(notice.number, number, outstanding, refused)
            {
                resolution.notice = None;
            }
        }
    }
}

/// The reader of a words message held in the live inbox, if it is a person's.
#[must_use]
pub fn words_address(task: &crate::TaskRecord, word: &Word) -> Option<crate::PersonAddress> {
    if word.kind != MessageKind::Words {
        return None;
    }
    if let Phase::Ended(_) = task.phase {
        return None;
    }
    if let crate::Executor::Person(address) = task.executor() {
        return Some(match task.taken_by() {
            Some(person) => crate::PersonAddress::Person(person),
            None => address,
        });
    }
    if let Some(crate::Passed { requester: true, .. }) = word.passed
        && let Party::Person(person) = task.requester
    {
        return Some(crate::PersonAddress::Person(person));
    }
    None
}

pub(crate) fn take_words(domain: &mut Domain, env: &Env<Limits>, number: u64, through: u64, out: &mut Queue<Request>) {
    let task = &mut task_mut(domain, number).expect("admitted words task still live").record;
    let mut kept = List::with_capacity(u32::try_from(task.inbox.len()).expect("bounded inbox count"));
    for word in core::mem::replace(&mut task.inbox, Box::new([])) {
        if word.number > through || words_address(task, &word).is_none() {
            kept.push(word).expect("retained subset fits");
        }
    }
    task.inbox = kept.into_boxed();
    publish(domain, env, number, out);
}

pub(crate) fn fence_takes(number: u64, read: u64, outstanding: Option<&[u64]>, refused: &[u64]) -> bool {
    if number > read || refused.contains(&number) {
        return false;
    }
    match outstanding {
        Some(offered) => offered.contains(&number),
        None => true,
    }
}

/// The one finish word has its own reserved room beside the merged amendment.
pub(crate) fn finish_word(task: &crate::TaskRecord, message: u64) -> bool {
    match &task.grace {
        Some(grace) => grace.message == message,
        None => false,
    }
}

pub(crate) fn question_credit(
    domain: &Domain,
    source: u64,
    asked: u64,
    word: &Word,
    answering_person: Option<u64>,
) -> QuestionCredit {
    let requester = record(domain, asked).expect("question reader live").requester;
    let answerer = match requester {
        Party::Person(person) if passed_to_person(word) || answering_person == Some(person) => requester,
        Party::Person(_) | Party::Task(_) | Party::Deployment { .. } => Party::Task(asked),
    };
    QuestionCredit {
        number: word.number,
        answerer,
        asked: Party::Task(asked),
        line: record(domain, source).expect("question source live").activity.checked_add(1).expect("activity room"),
        offer: None,
        passed: word.passed,
    }
}

/// Received question positions and original outgoing credits share the core
/// history cache admission. A carried direct question uses its existing credit.
pub(crate) fn received_credits(requester: Party, lines: &[crate::QuestionLine], credits: &[QuestionCredit]) -> usize {
    let Party::Person(_) = requester else {
        return 0;
    };
    let mut received = 0_usize;
    for line in lines {
        let mut present = false;
        for credit in credits {
            present |= credit.number == line.message;
        }
        if line.answer.is_none() && !present {
            received = received.checked_add(1).expect("bounded received questions");
        }
    }
    received
}

fn procedure_credit(domain: &Domain, word: &Word) -> Option<crate::NoticeCredit> {
    if word.kind != MessageKind::Question {
        return None;
    }
    let asker = match word.from {
        Party::Task(asker) => asker,
        Party::Person(_) | Party::Deployment { .. } => return None,
    };
    match record(domain, asker)?.executor() {
        crate::Executor::Procedure { .. } => Some(crate::NoticeCredit { asker, question: word.number }),
        crate::Executor::Agent { .. } | crate::Executor::Person(_) | crate::Executor::Job { .. } => None,
    }
}

fn is_person(party: Party) -> bool {
    match party {
        Party::Person(_) => true,
        Party::Task(_) | Party::Deployment { .. } => false,
    }
}

/// Talk words use the same admission plan as a message; no talk changes before it fits.
pub(crate) fn talk(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    project: u32,
    operation: crate::Message,
    out: &mut Queue<Request>,
) {
    let number = operation.task;
    let party = match operation.word.from {
        Party::Person(party) => party,
        Party::Task(_) | Party::Deployment { .. } => {
            crate::capacity::refused(domain, env, to, crate::Problem::new(Some(number), Refusal::State), out);
            return;
        }
    };
    let plan = match check_message(domain, &crate::compound::Staged::new(0), env, project, operation, true) {
        Ok(plan) => plan,
        Err(problem) => {
            crate::capacity::refused(domain, env, to, *problem, out);
            return;
        }
    };
    let task = task_mut(domain, number).expect("message admission names live task");
    let refusal = if task.record.flags.ended_by != crate::EndedBy::Standing {
        Some(Refusal::NotStanding)
    } else if let Some(talk) = task.record.talk() {
        if talk.party != party
            && crate::talk_state(Some(talk), task.record.session(), env.wall) == crate::TalkState::Open
        {
            Some(Refusal::TalkOpen { party: talk.party })
        } else {
            None
        }
    } else {
        None
    };
    if let Some(why) = refusal {
        crate::capacity::refused(domain, env, to, crate::Problem::new(Some(number), why), out);
        return;
    }
    if crate::talk_state(task.record.talk(), task.record.session(), env.wall) == crate::TalkState::Lapsed {
        crate::session::leave(&mut task.record, env.wall, true, out);
    }
    if let Some(talk) = &mut task.record.agent_mut().expect("a standing task has an agent").talk {
        talk.last = env.wall;
    } else {
        crate::session::end(&mut task.record, env.wall, crate::SessionEnd::Talk, out);
        task.record.agent_mut().expect("a standing task has an agent").talk =
            Some(crate::Talk { party, opened: env.wall, last: env.wall });
        crate::activity::append(&mut task.record, env.wall, crate::Line::TalkOpened { party }, out);
    }
    let (task, word) = apply_message(domain, env, plan, out);
    out.push(Request::Sent { reply_to: to, task, word });
}

pub(crate) fn leave(
    domain: &mut Domain,
    env: &Env<Limits>,
    to: ReplyTo,
    project: u32,
    leaving: (u64, u64, bool),
    out: &mut Queue<Request>,
) {
    let (number, party, maintainer) = leaving;
    let why = if !domain.ready() {
        Some(Refusal::NotReady)
    } else if let Some(task) = record(domain, number) {
        if task.project != project {
            Some(Refusal::Unknown)
        } else if let Some(talk) = task.talk() {
            if talk.party == party || maintainer { None } else { Some(Refusal::NoTalk) }
        } else {
            Some(Refusal::NoTalk)
        }
    } else {
        Some(Refusal::Unknown)
    };
    if let Some(why) = why {
        crate::capacity::refused(domain, env, to, crate::Problem::new(Some(number), why), out);
        return;
    }
    let task = task_mut(domain, number).expect("leave names live task");
    crate::session::leave(&mut task.record, env.wall, false, out);
    publish(domain, env, number, out);
    out.push(Request::Done { reply_to: to });
}
