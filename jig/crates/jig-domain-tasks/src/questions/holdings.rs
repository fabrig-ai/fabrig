//! Current holders, fence-taken entries and reminders (jig/docs/design/domain/tasks/deferrals.md, 2, 4 and 5).
pub(crate) mod conditions;
pub(crate) mod escalation;
pub(crate) mod pace;

use super::{OpenQuestion, changed};
use crate::domain::{Domain, record, snapshot, task_mut};
use crate::{
    Active, DeferUntil, Deferral, EscalationHolder, Heard, HoldingEntryKind, HoldingRef, HoldingState, Limits,
    MessageKind, NumberedEntry, Party, Phase, QuestionCredit, Request, TaskRecord, Word,
};
use alloc::boxed::Box;
use skein_lib::{Decimal, Env, List, Queue, Wall, Writer};

/// What the waiting section needs besides the original question words.
#[derive(Debug)]
pub struct WaitingQuestion {
    pub open: OpenQuestion,
    pub passed_up: bool,
    pub deferral: Option<Deferral>,
    pub context: Option<Deferral>,
}

#[expect(clippy::manual_find, reason = "step code finds the credit without an iterator closure")]
pub(super) fn credit_for(domain: &Domain, asker: u64, question: u64) -> Option<&QuestionCredit> {
    for credit in &record(domain, asker)?.questions {
        if credit.number == question {
            return Some(credit);
        }
    }
    None
}

fn first_credit(domain: &Domain, holder: u64, question: u64) -> Option<(u64, &QuestionCredit)> {
    let asker = *domain.question_owners.get(&question)?;
    let credit = credit_for(domain, asker, question)?;
    if credit.offer.is_none() && credit.answerer == Party::Task(holder) { Some((asker, credit)) } else { None }
}

pub(super) fn first_asker(domain: &Domain, holder: u64, question: u64) -> Option<u64> {
    let (asker, _) = first_credit(domain, holder, question)?;
    Some(asker)
}

fn heard(holding: Option<&HoldingState>) -> bool {
    if let Some(holding) = holding { holding.heard.is_some() } else { false }
}

fn deferred(holding: Option<&HoldingState>) -> bool {
    if let Some(holding) = holding { holding.deferral.is_some() } else { false }
}

impl Domain {
    /// Questions currently held by this task, whether or not it has seen them.
    #[must_use]
    pub fn held_questions(&self, holder: u64) -> List<OpenQuestion> {
        let Some(row) = record(self, holder) else { return List::with_capacity(0) };
        let mut questions = List::uncapped();
        for position in &row.question_lines {
            if position.answer.is_none()
                && let Some((asker, credit)) = first_credit(self, holder, position.message)
            {
                questions
                    .push(OpenQuestion { asker, number: credit.number, line: credit.line })
                    .expect("bounded first holdings");
            }
        }
        for (&(_, number), &asker) in self.passed_questions.range((holder, 0)..=(holder, u64::MAX)) {
            // An ending can remove the credit before the decision republishes its index.
            if let Some(credit) = credit_for(self, asker, number)
                && credit.ticket(asker).current_task() == Some(holder)
            {
                questions.push(OpenQuestion { asker, number, line: credit.line }).expect("bounded passed holdings");
            }
        }
        questions
    }

    /// First positions stay visible even after passing on, then seen passed-up questions follow.
    #[must_use]
    pub fn waiting_questions(&self, holder: u64) -> List<WaitingQuestion> {
        let Some(row) = record(self, holder) else { return List::with_capacity(0) };
        let mut questions = List::uncapped();
        for &open in &self.open_questions(holder) {
            let mut deferral = None;
            if first_asker(self, holder, open.number).is_some() {
                for position in &row.question_lines {
                    if position.message == open.number
                        && let Some(holding) = &position.holding
                    {
                        deferral.clone_from(&holding.deferral);
                    }
                }
            }
            questions
                .push(WaitingQuestion { open, passed_up: false, deferral, context: None })
                .expect("bounded positions");
        }
        for (&(_, question), &asker) in self.passed_questions.range((holder, 0)..=(holder, u64::MAX)) {
            let credit = credit_for(self, asker, question).expect("indexed passed question");
            let offer = credit.offer.as_ref().expect("passed question retains offer");
            if let Some(holding) = &offer.holding
                && holding.heard.is_some()
            {
                let open = OpenQuestion { asker, number: question, line: credit.line };
                questions
                    .push(WaitingQuestion {
                        open,
                        passed_up: true,
                        deferral: holding.deferral.clone(),
                        context: offer.context.clone(),
                    })
                    .expect("bounded passed questions");
            }
        }
        questions
    }
}

pub(crate) fn has_question(domain: &Domain, row: &TaskRecord) -> bool {
    for position in &row.question_lines {
        if position.answer.is_none() && first_asker(domain, row.number, position.message).is_some() {
            return true;
        }
    }
    domain.passed_questions.range((row.number, 0)..=(row.number, u64::MAX)).next().is_some()
}

pub(crate) fn gives_reason(domain: &Domain, row: &TaskRecord) -> bool {
    for position in &row.question_lines {
        if position.answer.is_none()
            && !deferred(position.holding.as_ref())
            && first_asker(domain, row.number, position.message).is_some()
        {
            return true;
        }
    }
    for (&(_, question), &asker) in domain.passed_questions.range((row.number, 0)..=(row.number, u64::MAX)) {
        let credit = credit_for(domain, asker, question).expect("indexed passed question");
        let offer = credit.offer.as_ref().expect("passed question retains offer");
        if !deferred(offer.holding.as_ref()) {
            return true;
        }
    }
    false
}

pub(crate) fn quiet_delivery(domain: &Domain, row: &TaskRecord, word: &Word) -> bool {
    if word.kind == MessageKind::Question && first_asker(domain, row.number, word.number).is_some() {
        for position in &row.question_lines {
            if position.message == word.number {
                return heard(position.holding.as_ref()) || deferred(position.holding.as_ref());
            }
        }
    }
    if let MessageKind::PassedQuestion { question } = word.kind
        && let Some(&asker) = domain.passed_questions.get(&(row.number, question))
        && let Some(offer) = &credit_for(domain, asker, question).expect("indexed passed question").offer
        && let Some(relay) = &offer.relay
        && relay.entry == word.number
    {
        return heard(offer.holding.as_ref()) || deferred(offer.holding.as_ref());
    }
    false
}

pub(crate) fn restore_heard(domain: &mut Domain, env: &Env<Limits>) {
    for holder in snapshot(domain, env.limits.tasks).into_boxed() {
        let row = record(domain, holder).expect("restored task live");
        let mut inferred = List::uncapped();
        for position in &row.question_lines {
            if position.answer.is_none()
                && position.holding.is_none()
                && first_asker(domain, holder, position.message).is_some()
                && !has_word(row, position.message)
            {
                inferred.push(position.message).expect("bounded received positions");
            }
        }
        let row = &mut task_mut(domain, holder).expect("restored task live").record;
        let mut updated = false;
        for position in &mut row.question_lines {
            if inferred.as_slice().contains(&position.message) {
                position.holding = Some(HoldingState { heard: Some(Heard::UNDATED), ..HoldingState::EMPTY });
            }
            updated |= date_undated_receipt(position.holding.as_mut(), env.wall);
        }
        for credit in &mut row.questions {
            if let Some(offer) = &mut credit.offer {
                updated |= date_undated_receipt(offer.holding.as_mut(), env.wall);
            }
        }
        updated |= crate::words::restore(row, env.wall);
        if updated {
            changed(domain, holder);
        }
    }
}

fn date_undated_receipt(holding: Option<&mut HoldingState>, at: Wall) -> bool {
    let Some(holding) = holding else { return false };
    if holding.heard != Some(Heard::UNDATED) || holding.mark.is_some() {
        return false;
    }
    holding.heard = Some(Heard { attempt: 0, at });
    holding.mark = Some(at);
    true
}

fn has_word(row: &TaskRecord, number: u64) -> bool {
    for word in &row.inbox {
        if word.number == number && word.kind == MessageKind::Question {
            return true;
        }
    }
    false
}

#[derive(Clone, Copy, Debug)]
enum Location {
    First,
    Passed,
}

#[derive(Debug)]
struct Taken {
    owner: u64,
    question: u64,
    location: Location,
    hearing: bool,
    reminder: bool,
    met: bool,
}

impl Taken {
    fn include_entries(&mut self, holding: Option<&HoldingState>, read: u64, offered: Option<&[u64]>, refused: &[u64]) {
        if let Some(holding) = holding {
            if let Some(number) = holding.reminder {
                self.reminder = crate::inbox::fence_takes(number, read, offered, refused);
            }
            if let Some(deferral) = &holding.deferral
                && let Some(number) = deferral.met
            {
                self.met = crate::inbox::fence_takes(number, read, offered, refused);
            }
        }
    }

    fn any(&self) -> bool {
        self.hearing || self.reminder || self.met
    }
}

/// A run takes its exact offers; a procedure takes the whole fenced prefix.
pub(crate) fn take(domain: &mut Domain, holder: u64, read: u64, offered: Option<&[u64]>, attempt: u64, wall: Wall) {
    let row = record(domain, holder).expect("fence holder live");
    let mut taken = List::uncapped();
    for position in &row.question_lines {
        if position.answer.is_some() || first_asker(domain, holder, position.message).is_none() {
            continue;
        }
        let question = position.message;
        let holding = position.holding.as_ref();
        let hearing = !heard(holding)
            && crate::inbox::fence_takes(question, read, offered, row.refused())
            && has_word(row, question);
        let mut change =
            Taken { owner: holder, question, location: Location::First, hearing, reminder: false, met: false };
        change.include_entries(holding, read, offered, row.refused());
        if change.any() {
            taken.push(change).expect("bounded fence");
        }
    }
    for (&(_, question), &asker) in domain.passed_questions.range((holder, 0)..=(holder, u64::MAX)) {
        let credit = credit_for(domain, asker, question).expect("indexed passed question");
        let offer = credit.offer.as_ref().expect("passed question retains offer");
        let holding = offer.holding.as_ref();
        let hearing = if let Some(relay) = &offer.relay {
            !heard(holding) && crate::inbox::fence_takes(relay.entry, read, offered, row.refused())
        } else {
            false
        };
        let mut change =
            Taken { owner: asker, question, location: Location::Passed, hearing, reminder: false, met: false };
        change.include_entries(holding, read, offered, row.refused());
        if change.any() {
            taken.push(change).expect("bounded fence");
        }
    }
    for change in taken.into_boxed() {
        let holding = slot(domain, change.owner, change.question, change.location).expect("fenced holding is live");
        let holding = holding.get_or_insert(HoldingState::EMPTY);
        if change.hearing {
            // Fence ordinals are wider than receipt attempts. An unrepresentable attempt is unknown.
            holding.heard = Some(Heard { attempt: u32::try_from(attempt).unwrap_or(0), at: wall });
        }
        holding.mark = Some(wall);
        if change.reminder {
            holding.reminder = None;
            holding.reminded = true;
        }
        if change.met {
            holding.deferral = None;
        }
        changed(domain, change.owner);
    }
}

fn slot(domain: &mut Domain, owner: u64, question: u64, location: Location) -> Option<&mut Option<HoldingState>> {
    let row = &mut task_mut(domain, owner)?.record;
    match location {
        Location::Passed => {
            for credit in &mut row.questions {
                if credit.number == question {
                    return Some(&mut credit.offer.as_mut()?.holding);
                }
            }
        }
        Location::First => {
            for position in &mut row.question_lines {
                if position.message == question && position.answer.is_none() {
                    return Some(&mut position.holding);
                }
            }
        }
    }
    None
}

pub(crate) fn numbered(
    domain: &mut Domain,
    env: &Env<Limits>,
    holder: u64,
    entries: &[NumberedEntry],
    out: &mut Queue<Request>,
) {
    let Some(row) = record(domain, holder) else { return };
    let mutable = crate::moving::mutable(&row.phase);
    let parked = row.phase == Phase::Active(Active::Idle) || row.phase == Phase::Active(Active::Due);
    let mut words = List::uncapped();
    for numbered in entries {
        let NumberedEntry { entry, number } = numbered;
        let question = match &entry.holding {
            HoldingRef::Question { question } if mutable => *question,
            HoldingRef::Question { .. } => continue,
            HoldingRef::Decision { decision } => {
                if let Some(stall) = decision.stall(domain, &env.limits, holder, env.wall) {
                    out.push(stall);
                    continue;
                }
                if mutable && let Some(word) = crate::decision_holdings::numbered(domain, env, holder, numbered) {
                    words.push(word).expect("numbered entries fit");
                }
                continue;
            }
            HoldingRef::Message { message } => {
                if mutable && let Some(word) = crate::words::numbered(domain, &env.limits, holder, *message, numbered) {
                    words.push(word).expect("numbered entries fit");
                    changed(domain, holder);
                }
                continue;
            }
            HoldingRef::Connector { .. } => {
                if (mutable || entry.kind == HoldingEntryKind::Offer)
                    && let Some(word) = crate::connector_holdings::numbered(domain, &env.limits, holder, numbered, out)
                {
                    words.push(word).expect("numbered entries fit");
                    changed(domain, holder);
                }
                continue;
            }
        };
        let number = *number;
        let Some(&asker) = domain.question_owners.get(&question) else { continue };
        let Some(credit) = credit_for(domain, asker, question) else { continue };
        let (owner, location) = match &credit.offer {
            Some(offer) if offer.holder == EscalationHolder::Task(holder) => (asker, Location::Passed),
            None if credit.answerer == Party::Task(holder) => (holder, Location::First),
            Some(_) | None => continue,
        };
        let Some(Some(holding)) = slot(domain, owner, question, location) else { continue };
        let mut condition = None;
        // Selection applies the park or pace rule. Only a still-owed holding takes its number.
        match entry.kind {
            HoldingEntryKind::Reminder if parked && pace::owed(holding) => holding.reminder = Some(number),
            HoldingEntryKind::Met => {
                let Some(deferral) = &mut holding.deferral else { continue };
                if deferral.met.is_some() {
                    continue;
                }
                deferral.met = Some(number);
                condition = deferral.condition;
            }
            HoldingEntryKind::Reminder | HoldingEntryKind::Offer => continue,
        }
        words.push(entry_word(asker, question, number, entry.kind, holding)).expect("numbered entries fit");
        if let Some(condition) = condition {
            crate::deferrals::disarm(domain, &env.limits, holder, condition);
        }
        changed(domain, owner);
    }
    pace::changed(domain, holder);
    // All entries are already present before the first wake builds the context.
    for word in words.into_boxed() {
        crate::wake::received(domain, env, holder, None, word, out);
    }
}

/// Whether this projection has priority in the run's start list.
#[must_use]
#[expect(clippy::match_like_matches_macro, reason = "step code names the projected kinds without matches!")]
pub fn holding_entry(kind: &MessageKind) -> bool {
    if let MessageKind::QuestionReminder { .. }
    | MessageKind::DeferralMet { .. }
    | MessageKind::HoldingReminder
    | MessageKind::HoldingMet = kind
    {
        true
    } else {
        false
    }
}

pub(super) fn project(entries: &mut List<Word>, asker: u64, question: u64, holding: Option<&HoldingState>) {
    let Some(holding) = holding else { return };
    if let Some(number) = holding.reminder {
        entries
            .push(entry_word(asker, question, number, HoldingEntryKind::Reminder, holding))
            .expect("bounded reminders");
    }
    if let Some(deferral) = &holding.deferral
        && let Some(number) = deferral.met
    {
        entries.push(entry_word(asker, question, number, HoldingEntryKind::Met, holding)).expect("bounded deferrals");
    }
}

fn entry_word(asker: u64, question: u64, number: u64, kind: HoldingEntryKind, holding: &HoldingState) -> Word {
    let q = Decimal::of(question);
    let (kind, words, at) = match kind {
        HoldingEntryKind::Offer => unreachable!("a question has no connector offer"),
        HoldingEntryKind::Reminder => (
            MessageKind::QuestionReminder { question },
            text(&[b"Question ", q.as_bytes(), b" is still open: answer it, or defer it naming what you wait for."]),
            // The holding keeps the number, not an arrival clock. Projection must not
            // change when the task moves from due to preparing.
            Wall::EPOCH,
        ),
        HoldingEntryKind::Met => {
            let deferral = holding.deferral.as_ref().expect("met entry has deferral");
            let cause = met_cause(deferral.until);
            (
                MessageKind::DeferralMet { question },
                text(&[
                    b"Your deferral of question ",
                    q.as_bytes(),
                    b" is met: ",
                    &cause,
                    b". You deferred it because ",
                    &deferral.words,
                    b". Answer it, or defer it again.",
                ]),
                deferral.since,
            )
        }
    };
    Word {
        forced: false,
        number,
        from: Party::Task(asker),
        kind,
        words,
        at,
        hits: 1,
        eligible: true,
        each: false,
        passed: None,
    }
}

pub(crate) fn met_cause(until: DeferUntil) -> Box<[u8]> {
    match until {
        DeferUntil::Answer { question } => {
            text(&[b"the answer to question ", Decimal::of(question).as_bytes(), b" has come"])
        }
        DeferUntil::Task { task } => text(&[b"task ", Decimal::of(task).as_bytes(), b" has ended"]),
        DeferUntil::At { .. } => b"the time you named has come".as_slice().into(),
    }
}

fn text(parts: &[&[u8]]) -> Box<[u8]> {
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len()).expect("holding entry words fit");
    }
    let mut writer = Writer::new(length);
    for part in parts {
        writer.put(part).expect("measured holding entry words");
    }
    writer.finish()
}
