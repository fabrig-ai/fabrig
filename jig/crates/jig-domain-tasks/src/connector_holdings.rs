//! Connector assignments and their numbered entries (jig/docs/design/domain/tasks/holdings.md, 2–6 and 8).
use crate::deferrals::{self, UntilCheck};
use crate::domain::{Domain, publish, record, task_mut};
use crate::questions::holdings::pace;
use crate::{
    AgentPart, ConnectorHolding, DeferUntil, Deferral, DeferralRefusal, Executor, Heard, HoldingAdmission,
    HoldingEntry, HoldingEntryKind, HoldingRef, HoldingState, Limits, MessageKind, NumberedEntry, Party, Problem,
    Refusal, Request, TaskRecord, Word,
};
use alloc::boxed::Box;
use jig_domain_contract::topics::HoldingNews;
use skein_lib::{Env, List, Queue, ReplyTo, Wall, usize_of};

#[expect(clippy::manual_find, reason = "step code scans the bounded connector holdings without closures")]
fn find<'a>(row: &'a TaskRecord, connector: u16, subject: &[u8]) -> Option<&'a ConnectorHolding> {
    for holding in row.connector_holdings() {
        if holding.connector == connector && &*holding.subject == subject {
            return Some(holding);
        }
    }
    None
}

fn valid(subject: &[u8], line: &[u8]) -> bool {
    if !(1..=64).contains(&subject.len()) || !(1..=256).contains(&line.len()) {
        return false;
    }
    if !skein_lib::bytes::is_utf8(line) {
        return false;
    }
    for line_break in [b"\n".as_slice(), b"\r", b"\x0b", b"\x0c", b"\xc2\x85", b"\xe2\x80\xa8", b"\xe2\x80\xa9"] {
        if skein_lib::bytes::find(line, line_break).is_some() {
            return false;
        }
    }
    true
}

#[expect(clippy::too_many_arguments, reason = "the connector and the task name the holding on the port")]
pub(crate) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    holder: u64,
    connector: u16,
    subject: Box<[u8]>,
    generation: u64,
    line: Box<[u8]>,
    wakes: bool,
    out: &mut Queue<Request>,
) {
    let recipient = if domain.ready() { record(domain, holder) } else { None };
    if let Some(row) = recipient
        && let Executor::Agent { .. } = row.executor()
    {
        let current = find(row, connector, &subject);
        if let Some(current) = current
            && generation <= current.generation
        {
            return;
        }
        if (row.connector_holdings().len() < usize_of(env.limits.inbox_messages) || current.is_some())
            && valid(&subject, &line)
        {
            if let Some(holding) = current
                && let Some(condition) = holding.condition()
            {
                deferrals::disarm(domain, &env.limits, holder, condition);
            }
            let row = &mut task_mut(domain, holder).expect("admitted holder live").record;
            let agent = row.agent_mut().expect("admitted connector holder is an agent");
            let mut kept = without(agent, connector, &subject);
            let holding = HoldingRef::Connector { connector, subject: subject.clone(), generation };
            kept.push(ConnectorHolding {
                connector,
                subject,
                generation,
                started: env.wall,
                line,
                wakes,
                entry: None,
                state: HoldingState::EMPTY,
            })
            .expect("one generation per subject within holding room");
            agent.connector_holdings = kept.into_boxed();
            out.push(Request::HoldingEntriesDue {
                task: holder,
                entries: Box::new([HoldingEntry { holding, kind: HoldingEntryKind::Offer }]),
            });
            return;
        }
    }
    out.push(Request::HoldingNews { connector, holder, subject, generation, news: HoldingNews::Refused });
}

fn without(agent: &mut AgentPart, connector: u16, subject: &[u8]) -> List<ConnectorHolding> {
    let mut kept = List::uncapped();
    for holding in core::mem::replace(&mut agent.connector_holdings, Box::new([])) {
        if holding.connector != connector || &*holding.subject != subject {
            kept.push(holding).expect("bounded retained holdings");
        }
    }
    kept
}

pub(crate) fn settle(
    domain: &mut Domain,
    env: &Env<Limits>,
    holder: u64,
    connector: u16,
    subject: &[u8],
    generation: u64,
    out: &mut Queue<Request>,
) {
    if !domain.ready() {
        return;
    }
    let Some(row) = record(domain, holder) else { return };
    let Some(holding) = find(row, connector, subject) else { return };
    if holding.generation != generation {
        return;
    }
    if let Some(condition) = holding.condition() {
        deferrals::disarm(domain, &env.limits, holder, condition);
    }
    let row = &mut task_mut(domain, holder).expect("settled holder live").record;
    let agent = row.agent_mut().expect("settled connector holder is an agent");
    agent.connector_holdings = without(agent, connector, subject).into_boxed();
    publish(domain, env, holder, out);
}

pub(crate) struct Defer {
    pub connector: u16,
    pub task: u64,
    pub subject: Box<[u8]>,
    pub generation: u64,
    pub attempt: u32,
    pub until: DeferUntil,
    pub words: Box<[u8]>,
}

pub(crate) fn defer(
    domain: &mut Domain,
    env: &Env<Limits>,
    act: Defer,
    admission: HoldingAdmission,
    out: &mut Queue<Request>,
) {
    if let Err(problem) = commit_deferral(domain, env, &act, admission, out) {
        let refusal = if problem.why == Refusal::Busy {
            DeferralRefusal::ConditionRoom
        } else {
            problem.deferral_check().unwrap_or(DeferralRefusal::ConditionRoom)
        };
        out.push(Request::HoldingNews {
            connector: act.connector,
            holder: act.task,
            subject: act.subject,
            generation: act.generation,
            news: HoldingNews::DeferRefused { refusal },
        });
    }
}

pub(crate) struct DeferSubject {
    pub task: u64,
    pub subject: Box<[u8]>,
    pub attempt: u32,
    pub until: DeferUntil,
    pub words: Box<[u8]>,
    pub message: u64,
}

pub(crate) fn defer_subject(
    domain: &mut Domain,
    env: &Env<Limits>,
    reply_to: ReplyTo,
    act: DeferSubject,
    admission: HoldingAdmission,
    out: &mut Queue<Request>,
) {
    let reply_to = match crate::domain::entrance(domain, reply_to, act.task) {
        Ok(reply_to) => reply_to,
        Err((reply_to, why)) => return crate::domain::refused(reply_to, Some(act.task), why, out),
    };
    if !(1..=64).contains(&act.subject.len()) {
        return crate::domain::refused(reply_to, Some(act.task), Refusal::State, out);
    }
    let Some(holding) = resolve_subject(domain, act.task, &act.subject) else {
        let mut problem = deferrals::refusal(act.task, DeferralRefusal::HoldingNotHeld);
        problem.set_deferral(problem.deferral_check(), Some(act.subject));
        return crate::capacity::refused(domain, env, reply_to, *problem, out);
    };
    let outcome = match holding {
        NamedHolding::Decision(decision) => crate::decision_holdings::defer(domain, env, decision, &act, admission),
        NamedHolding::Message { message } => crate::words::defer(domain, env, &act, message, admission, out),
        NamedHolding::Connector { connector, generation } => commit_deferral(
            domain,
            env,
            &Defer {
                connector,
                task: act.task,
                subject: act.subject.clone(),
                generation,
                attempt: act.attempt,
                until: act.until,
                words: act.words,
            },
            admission,
            out,
        ),
    };
    match outcome {
        Ok(()) => out.push(Request::Deferred { reply_to, message: act.message, subject: Some(act.subject) }),
        Err(mut problem) => {
            if let Some(DeferralRefusal::AtNotAllowed | DeferralRefusal::TaskNotWork { .. }) = problem.deferral_check()
            {
                // Their words name only the condition; the older layout reads a bare State refusal.
            } else {
                problem.set_deferral(problem.deferral_check(), Some(act.subject));
            }
            crate::capacity::refused(domain, env, reply_to, *problem, out);
        }
    }
}

// The named holding kinds and their dispatch are closed here, beside their admission.
enum NamedHolding {
    Decision(crate::DecisionRef),
    Connector { connector: u16, generation: u64 },
    Message { message: u64 },
}

fn resolve_subject(domain: &Domain, task: u64, subject: &[u8]) -> Option<NamedHolding> {
    let row = record(domain, task)?;
    let mut first: Option<&ConnectorHolding> = None;
    for holding in row.connector_holdings() {
        if &*holding.subject == subject
            && match first {
                Some(kept) => (holding.started, holding.connector) < (kept.started, kept.connector),
                None => true,
            }
        {
            first = Some(holding);
        }
    }
    if let Some(message) = crate::words::named(row, subject)
        && match first {
            Some(holding) => message.word.at <= holding.started,
            None => true,
        }
    {
        return Some(NamedHolding::Message { message: message.word.number });
    }
    if let Some(first) = first {
        Some(NamedHolding::Connector { connector: first.connector, generation: first.generation })
    } else {
        Some(NamedHolding::Decision(crate::decision_holdings::resolve(domain, task, subject)?))
    }
}

fn commit_deferral(
    domain: &mut Domain,
    env: &Env<Limits>,
    act: &Defer,
    admission: HoldingAdmission,
    out: &mut Queue<Request>,
) -> Result<(), Box<Problem>> {
    let condition = admit_deferral(domain, env, act, admission)?;
    let row = &mut task_mut(domain, act.task).expect("admitted holder live").record;
    let holding = find_mut(row, act.connector, &act.subject, act.generation).expect("admitted holding kept");
    holding.state.reminder = None;
    holding.state.deferral = Some(Deferral {
        until: act.until,
        words: act.words.clone(),
        since: env.wall,
        attempt: act.attempt,
        condition,
        met: None,
    });
    publish(domain, env, act.task, out);
    out.push(Request::HoldingNews {
        connector: act.connector,
        holder: act.task,
        subject: act.subject.clone(),
        generation: act.generation,
        news: HoldingNews::Deferred { attempt: act.attempt, until: act.until, words: act.words.clone() },
    });
    Ok(())
}

fn admit_deferral(
    domain: &mut Domain,
    env: &Env<Limits>,
    act: &Defer,
    admission: HoldingAdmission,
) -> Result<Option<u64>, Box<Problem>> {
    let missing = DeferralRefusal::HoldingNotHeld;
    let Some(row) = record(domain, act.task) else { return Err(deferrals::refusal(act.task, missing)) };
    let Some(holding) = find(row, act.connector, &act.subject) else {
        return Err(deferrals::refusal(act.task, missing));
    };
    if !domain.ready() || !crate::moving::mutable(&row.phase) || holding.generation != act.generation {
        return Err(deferrals::refusal(act.task, missing));
    }
    if !deferrals::valid_words(&act.words) {
        return Err(deferrals::refusal(act.task, DeferralRefusal::Words));
    }
    let old = holding.condition();
    let new = deferrals::check_until(
        domain,
        &env.limits,
        row,
        UntilCheck {
            until: act.until,
            asker: None,
            subscription: admission.subscription,
            reads_project: admission.reads_project,
            replacing: old,
        },
    )?;
    // All incoming edges in the circle walk lead to questions. This connector
    // holding cannot be reached again by following its condition.
    Ok(deferrals::replace_condition(domain, env, act.task, old, new))
}

impl ConnectorHolding {
    fn condition(&self) -> Option<u64> {
        self.state.deferral.as_ref()?.condition
    }

    pub(crate) fn reference(&self) -> HoldingRef {
        HoldingRef::Connector { connector: self.connector, subject: self.subject.clone(), generation: self.generation }
    }

    pub(crate) fn has_entry(&self, number: u64) -> bool {
        self.entry == Some(number) || self.state.reminder == Some(number) || self.met_number() == Some(number)
    }

    fn met_number(&self) -> Option<u64> {
        self.state.deferral.as_ref()?.met
    }
}

#[expect(clippy::manual_find, reason = "step code scans the bounded connector holdings without closures")]
fn find_mut<'a>(
    row: &'a mut TaskRecord,
    connector: u16,
    subject: &[u8],
    generation: u64,
) -> Option<&'a mut ConnectorHolding> {
    for holding in &mut row.agent_mut()?.connector_holdings {
        if holding.connector == connector && &*holding.subject == subject && holding.generation == generation {
            return Some(holding);
        }
    }
    None
}

pub(crate) fn numbered(
    domain: &mut Domain,
    limits: &Limits,
    holder: u64,
    entry: &NumberedEntry,
    out: &mut Queue<Request>,
) -> Option<Word> {
    let HoldingRef::Connector { connector, subject, generation } = &entry.entry.holding else { return None };
    let row = &mut task_mut(domain, holder)?.record;
    let holding = find_mut(row, *connector, subject, *generation)?;
    let number = entry.number;
    let mut condition = None;
    match entry.entry.kind {
        HoldingEntryKind::Offer if holding.entry.is_none() && holding.state.heard.is_none() => {
            holding.entry = Some(number);
        }
        HoldingEntryKind::Reminder if pace::owed(&holding.state) => holding.state.reminder = Some(number),
        HoldingEntryKind::Met => {
            let deferral = holding.state.deferral.as_mut()?;
            if deferral.met.is_some() {
                return None;
            }
            deferral.met = Some(number);
            condition = deferral.condition;
            deferral_ended(holder, holding, true, out);
        }
        HoldingEntryKind::Offer | HoldingEntryKind::Reminder => return None,
    }
    let word = entry_word(holder, holding, number, entry.entry.kind);
    if let Some(condition) = condition {
        deferrals::disarm(domain, limits, holder, condition);
    }
    Some(word)
}

pub(crate) fn project(row: &TaskRecord) -> Box<[Word]> {
    let mut entries = List::with_capacity(u32::try_from(row.connector_holdings().len()).expect("bounded holdings"));
    for holding in row.connector_holdings() {
        let entry = if let Some(deferral) = &holding.state.deferral {
            (deferral.met, HoldingEntryKind::Met)
        } else if holding.state.reminder.is_some() {
            (holding.state.reminder, HoldingEntryKind::Reminder)
        } else {
            (holding.entry, HoldingEntryKind::Offer)
        };
        if let (Some(number), kind) = entry {
            entries.push(entry_word(row.number, holding, number, kind)).expect("at most one entry per holding");
        }
    }
    entries.into_boxed()
}

fn entry_word(holder: u64, holding: &ConnectorHolding, number: u64, kind: HoldingEntryKind) -> Word {
    let (kind, words, at) = match kind {
        HoldingEntryKind::Offer => (
            MessageKind::Holding,
            skein_lib::bytes::concat(&[b"You hold ", &holding.subject, b": ", &holding.line]),
            Wall::EPOCH,
        ),
        HoldingEntryKind::Reminder => (
            MessageKind::HoldingReminder,
            skein_lib::bytes::concat(&[b"You heard ", &holding.subject, b" and left it: settle it or defer it."]),
            Wall::EPOCH,
        ),
        HoldingEntryKind::Met => {
            let deferral = holding.state.deferral.as_ref().expect("met entry has a deferral");
            let cause = crate::questions::holdings::met_cause(deferral.until);
            (
                MessageKind::HoldingMet,
                skein_lib::bytes::concat(&[
                    b"Your deferral of ",
                    &holding.subject,
                    b" is met: ",
                    &cause,
                    b". You deferred it because ",
                    &deferral.words,
                    b". Settle it, or defer it again.",
                ]),
                deferral.since,
            )
        }
    };
    let eligible = holding.wakes || kind != MessageKind::Holding;
    Word {
        forced: false,
        number,
        from: Party::Task(holder),
        kind,
        words,
        at,
        hits: 1,
        eligible,
        each: false,
        passed: None,
    }
}

pub(crate) fn take(
    row: &mut TaskRecord,
    read: Option<u64>,
    outstanding: &[u64],
    brief: &[u64],
    attempt: u64,
    at: Wall,
    out: &mut Queue<Request>,
) {
    let receipt = Heard { attempt: u32::try_from(attempt).unwrap_or(0), at };
    let holder = row.number;
    let Some(agent) = row.agent_mut() else { return };
    for holding in &mut agent.connector_holdings {
        if let Some(entry) = holding.entry
            && (brief.contains(&entry) || takes_page(entry, read, outstanding, &agent.refused))
        {
            heard(holder, holding, receipt, out);
            holding.state.mark = Some(at);
        }
        if let Some(entry) = holding.state.reminder
            && takes_page(entry, read, outstanding, &agent.refused)
        {
            holding.state.reminder = None;
            holding.state.reminded = true;
            holding.state.mark = Some(at);
        }
        if let Some(entry) = holding.met_number()
            && takes_page(entry, read, outstanding, &agent.refused)
        {
            clear_deferral(holder, holding, at, out);
            // A met entry already brought the holding back to the holder.
            holding.state.reminded = true;
        }
    }
}

fn takes_page(entry: u64, read: Option<u64>, outstanding: &[u64], refused: &[u64]) -> bool {
    match read {
        Some(read) => crate::inbox::fence_takes(entry, read, Some(outstanding), refused),
        None => false,
    }
}

fn heard(holder: u64, holding: &mut ConnectorHolding, receipt: Heard, out: &mut Queue<Request>) {
    holding.entry = None;
    if holding.state.heard.is_none() {
        holding.state.heard = Some(receipt);
        out.push(Request::HoldingNews {
            connector: holding.connector,
            holder,
            subject: holding.subject.clone(),
            generation: holding.generation,
            news: HoldingNews::Heard { attempt: receipt.attempt, at: receipt.at },
        });
    }
}

/// The act itself is a receipt if no fence took the offer.
pub(crate) fn lose_deferral(
    holder: u64,
    holding: &mut ConnectorHolding,
    at: Wall,
    out: &mut Queue<Request>,
) -> Option<u64> {
    let condition = clear_deferral(holder, holding, at, out);
    deferral_ended(holder, holding, false, out);
    condition
}

fn deferral_ended(holder: u64, holding: &ConnectorHolding, met: bool, out: &mut Queue<Request>) {
    out.push(Request::HoldingNews {
        connector: holding.connector,
        holder,
        subject: holding.subject.clone(),
        generation: holding.generation,
        news: HoldingNews::DeferralEnded { met },
    });
}

fn clear_deferral(holder: u64, holding: &mut ConnectorHolding, at: Wall, out: &mut Queue<Request>) -> Option<u64> {
    let deferral = holding.state.deferral.take().expect("ending connector deferral is kept");
    heard(holder, holding, Heard { attempt: deferral.attempt, at: deferral.since }, out);
    holding.state.mark = Some(at);
    deferral.condition
}

pub(crate) fn end(row: &mut TaskRecord, out: &mut Queue<Request>) {
    let holder = row.number;
    let Some(agent) = row.agent_mut() else { return };
    for holding in core::mem::replace(&mut agent.connector_holdings, Box::new([])) {
        out.push(Request::HoldingNews {
            connector: holding.connector,
            holder,
            subject: holding.subject,
            generation: holding.generation,
            news: HoldingNews::Ended,
        });
    }
}
