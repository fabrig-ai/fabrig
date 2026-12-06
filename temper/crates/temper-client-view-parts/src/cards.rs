//! Temper's cards read delivered objects and jig's public decision facts.
pub mod delegation;
pub mod proposal;
use crate::words::Words;
pub use crate::words::cards as words;
use alloc::boxed::Box;
use jig_client::contract as c;
use skein_ui::{Builder, Role, Run, phrases::Hole};
pub use words::CardWord as P;
pub fn text(b: &mut Builder, role: Role, value: &[u8]) {
    b.open(role);
    b.name(value);
    b.text(Run::Plain, value);
    b.close();
}
pub fn phrase(b: &mut Builder, words: &Words, word: P, holes: &[Hole]) {
    text(b, Role::Paragraph, &words::say(words, word, holes));
}
pub fn status(b: &mut Builder, words: &Words, word: P, holes: &[Hole]) {
    text(b, Role::Status, &words::say(words, word, holes));
}
#[must_use]
pub fn refusal_words(words: &Words, value: &c::Refusal) -> Box<[u8]> {
    let hole = match value {
        c::Refusal::Forgotten { .. } => unreachable!("a restore: restore-ctl"),
        c::Refusal::Judged { why, .. } => Some(Hole::Name(why.bytes().into())),
        c::Refusal::Recipe { words } => Some(Hole::Name(words.clone())),
        c::Refusal::Account { account, .. } => Some(Hole::Number(u64::from(*account))),
        c::Refusal::NotRequester { person } => Some(Hole::Number(*person)),
        c::Refusal::NotAPerson { party } => Some(Hole::Number(*party)),
        c::Refusal::Taken { by } => Some(Hole::Number(*by)),
        c::Refusal::Llm { model, .. } => Some(Hole::Name(words.model_name(model.bytes()))),
        c::Refusal::Stale(stale) => Some(Hole::Number(u64::from(stale.newest))),
        c::Refusal::Full(full) => Some(Hole::Number(u64::from(full.revision))),
        c::Refusal::AccountMove { .. }
        | c::Refusal::SignInRedirect { .. }
        | c::Refusal::NoEscalationHolder
        | c::Refusal::NameTaken
        | c::Refusal::Malformed { .. }
        | c::Refusal::Role { .. }
        | c::Refusal::NotWaiting
        | c::Refusal::NoFurther
        | c::Refusal::Authority { .. }
        | c::Refusal::Limit { .. }
        | c::Refusal::Moved { .. }
        | c::Refusal::Ended { .. }
        | c::Refusal::Unknown
        | c::Refusal::ProgramNameReserved
        | c::Refusal::NoTerminal
        | c::Refusal::LoginUnderWay
        | c::Refusal::NotLending
        | c::Refusal::NotOffered
        | c::Refusal::KeyConflict
        | c::Refusal::LiveTasks { .. }
        | c::Refusal::Circle { .. }
        | c::Refusal::Dependency { .. }
        | c::Refusal::Kept { .. }
        | c::Refusal::Unlinked { .. }
        | c::Refusal::QuestionAnswered { .. }
        | c::Refusal::Concluded { .. }
        | c::Refusal::Provider => None,
    };
    let name = words.say_refusal(value, hole.as_slice());
    crate::shared::live_tasks_words(name, value)
}
pub fn refusal(b: &mut Builder, words: &Words, value: &c::Refusal) {
    let name = refusal_words(words, value);
    b.open(Role::Status);
    b.style(crate::look::REFUSAL);
    b.name(&name);
    b.text(Run::Plain, &name);
    b.close();
    if let c::Refusal::Role { held: None } = value {
        phrase(b, words, P::NoHeldRole, &[]);
    }
}
/// Read the facts visible in this presentation without changing the offered act.
#[must_use]
pub fn decision_facts(
    page: Option<&c::ReadValue>,
    act: c::ActKind,
    budgets: c::Budgets,
) -> jig_client::facts::DecisionFacts {
    let mut facts = jig_client::facts::decision(page, act);
    if budgets == c::Budgets::Off {
        facts.funding.clear();
        if let Some(c::Effect::Move { .. }) = facts.effect {
            facts.effect = None;
        }
    }
    facts
}

pub fn decision(b: &mut Builder, words: &Words, page: Option<&c::ReadValue>, act: c::ActKind, budgets: c::Budgets) {
    let mut facts = decision_facts(page, act, budgets);
    facts.dangerous = false;
    if act == c::ActKind::Cancel {
        facts.effect = None;
    }
    for fact in &jig_client::words::decision(&facts, words.book(), words.language) {
        text(b, Role::Paragraph, fact);
    }
}
pub(crate) fn full_progress(
    b: &mut Builder,
    words: &Words,
    root: &temper_client_domain::Domain,
    request: skein_lib::Token,
) -> bool {
    let key = jig_client::Key { asker: temper_client_domain::owner::Owner::Forge.asker(), number: request.raw() };
    if let Some(pending) = root.client().pending(key)
        && let jig_client::Progress::Retrying { why: jig_client::Retry::Full { held, room_at } } = pending.progress
    {
        answers_full(b, words, held, room_at);
        true
    } else {
        false
    }
}
pub fn answers_full(b: &mut Builder, words: &Words, held: u32, room_at: skein_lib::Wall) {
    status(b, words, P::AnswersFull, &[Hole::Number(u64::from(held)), Hole::Wall(room_at)]);
}
pub fn progress(b: &mut Builder, words: &Words, value: jig_client::Progress) {
    if let jig_client::Progress::Retrying { why: jig_client::Retry::Full { held, room_at } } = value {
        answers_full(b, words, held, room_at);
        return;
    }
    status(
        b,
        words,
        match value {
            jig_client::Progress::InFlight => P::InFlight,
            jig_client::Progress::Retrying { .. } => P::Retrying,
            jig_client::Progress::Parked | jig_client::Progress::NotServed => P::Parked,
            jig_client::Progress::Unknown => P::Unknown,
        },
        &[],
    );
}
pub fn outcome(b: &mut Builder, words: &Words, value: &c::Outcome) {
    // The outcome names the engine's answer; it is never inferred from local state.
    let phrase = match value {
        c::Outcome::Restored { .. } => unreachable!("a restore: restore-ctl"),
        c::Outcome::Document(value) => return owner_outcome(b, words, value),

        c::Outcome::WorkerPauseAsked { .. }
        | c::Outcome::Account(_)
        | c::Outcome::SettingsChanged(_)
        | c::Outcome::MovedToNewest(_)
        | c::Outcome::BudgetsSet(_)
        | c::Outcome::Made { .. } => P::Applied,
    };
    status(b, words, phrase, &[]);
}
fn decided(b: &mut Builder, words: &Words, how: &c::Decision) {
    status(
        b,
        words,
        match how {
            c::Decision::Accepted => P::Accepted,
            c::Decision::Rejected { .. } => P::Rejected,
            c::Decision::PassedUp => P::ProposeInstead,
            c::Decision::Released { .. } => P::Released,
            c::Decision::LeftHeld { .. } => P::LeftHeld,
        },
        &[],
    );
}
fn owner_outcome(b: &mut Builder, words: &Words, value: &c::DocumentOutcome) {
    use c::DocumentOutcome as O;
    let word = match value {
        O::AccountLoginAsked { .. } => return,
        O::Cancelled { .. } => P::Cancelled,
        O::Released { .. } | O::Lifted { .. } => P::Released,
        O::PersonTaken { .. } => P::Taken,
        O::PersonHandedBack { .. } => P::HandedBack,
        O::PersonAnswered { .. } | O::QuestionAnswered { .. } => P::Answered,
        O::ProposalDecided { choice, .. } => match choice {
            c::ProposalChoice::Accepted => P::Accepted,
            c::ProposalChoice::Rejected => P::Rejected,
            c::ProposalChoice::Passed => P::ProposeInstead,
            c::ProposalChoice::Withdrawn | c::ProposalChoice::Stale => P::Cancelled,
        },
        O::EscalationDecided { choice, .. } => match choice {
            c::EscalationChoice::Released => P::Released,
            c::EscalationChoice::Rejected => P::LeftHeld,
            c::EscalationChoice::Passed => P::ProposeInstead,
        },
        O::AccountMovedIn { .. }
        | O::Created { .. }
        | O::Compound { .. }
        | O::MarkedSeen { .. }
        | O::NoteEdited { .. }
        | O::ProjectMade { .. }
        | O::ProjectRemoved { .. }
        | O::VisibilitySet { .. }
        | O::Renamed { .. }
        | O::ServiceMade { .. }
        | O::Adopted { .. }
        | O::Left { .. }
        | O::Concluded { .. }
        | O::Stopped { .. }
        | O::Moved { .. }
        | O::Said { .. }
        | O::Amended { .. }
        | O::Proposed { .. }
        | O::Withdrawn { .. }
        | O::RolesSet { .. }
        | O::PolicyChanged { .. }
        | O::PoolSet { .. }
        | O::AccountKeyKept { .. }
        | O::AccountFinishing { .. }
        | O::AccountChanged
        | O::AccountRemoved { .. } => P::Applied,
        O::AccountProgramDeclared { name: declared, .. } => {
            status(b, words, P::Applied, &[]);
            b.text(Run::Plain, declared);
            return;
        }
        O::AccountSignInStarted { .. } => P::AccountSignInStarted,
        O::AccountSignedOut { .. } => P::AccountSignedOut,
    };
    status(b, words, word, &[]);
}

pub fn document(b: &mut Builder, value: &c::DocumentText) {
    skein_ui::markdown::read(value.bytes(), 3, b);
}
pub fn specification(b: &mut Builder, value: &c::SpecificationDocument, words: &Words) {
    document(b, &value.specification.words);
    specification_facts(b, value, words);
}
/// A card keeps its spec under a supplied name, or when it adds to the title (client/pages/shared-behaviour.md, 1).
pub fn specification_after_title(b: &mut Builder, value: &c::SpecificationDocument, chip: &c::Chip, words: &Words) {
    specification_body(b, &value.specification.words, chip, false);
    specification_facts(b, value, words);
}
/// Card words omit a repeated title in their from line, but not under a supplied name.
/// temper/docs/design/client/pages/needs-you.md, 1, Its title once.
pub fn specification_words(
    b: &mut Builder,
    value: &c::SpecificationDocument,
    chip: &c::Chip,
    words: &Words,
    title_in_from: bool,
) {
    let text = &value.specification.words;
    specification_body(b, text, chip, title_in_from);
    if text.cut {
        status(b, words, P::Cut, &[]);
    }
}
fn specification_body(b: &mut Builder, text: &c::DocumentText, chip: &c::Chip, title_in_from: bool) {
    if title_in_from {
        skein_ui::markdown::read(crate::shared::after_title(text), 3, b);
    } else if chip.name.is_some() || !crate::shared::only_title(text) {
        document(b, text);
    }
}
pub fn specification_facts(b: &mut Builder, value: &c::SpecificationDocument, words: &Words) {
    for parameter in &value.specification.parameters {
        match parameter {
            c::ParameterDocument::Number { name, value } => {
                phrase(b, words, P::ParameterNumber, &[Hole::Number(u64::from(*name)), Hole::Number(*value)]);
            }
            c::ParameterDocument::Bytes { name, value } => {
                phrase(b, words, P::ParameterBytes, &[Hole::Number(u64::from(*name)), self::name(value.bytes())]);
            }
            c::ParameterDocument::Resource { name, connector, resource } => phrase(
                b,
                words,
                P::ParameterResource,
                &[Hole::Number(u64::from(*name)), Hole::Number(*resource), Hole::Number(u64::from(*connector))],
            ),
        }
    }
    for task in &value.specification.inputs {
        phrase(b, words, P::Input, &[Hole::Number(*task)]);
    }
    if value.has_loss() {
        status(b, words, P::Cut, &[]);
    }
}
pub fn recipient(b: &mut Builder, words: &Words, to: &c::Recipient) {
    match to {
        c::Recipient::Party(number) => phrase(b, words, P::ToPerson, &[Hole::Number(*number)]),
        c::Recipient::Role { project, role } => {
            phrase(b, words, P::ToRole, &[Hole::Number(u64::from(*role)), Hole::Number(u64::from(*project))]);
        }
        c::Recipient::Roles { project, roles } => {
            for role in roles {
                phrase(b, words, P::ToRole, &[Hole::Number(u64::from(*role)), Hole::Number(u64::from(*project))]);
            }
        }
        c::Recipient::Task(number) => phrase(b, words, P::ToTask, &[Hole::Number(*number)]),
    }
}
pub fn value(b: &mut Builder, result: &c::ResultValue, _words: &Words) {
    match result {
        c::ResultValue::Report(text)
        | c::ResultValue::Failure(text)
        | c::ResultValue::Words(text)
        | c::ResultValue::OwnerVerdict { words: text, .. }
        | c::ResultValue::Verdict { words: text, .. }
        | c::ResultValue::Connector { summary: text, .. }
        | c::ResultValue::Change { words: text, .. }
        | c::ResultValue::Choice { reason: text, .. } => document(b, text),
        c::ResultValue::Approved { words: text, .. } => {
            if let Some(text) = text {
                document(b, text);
            }
        }
    }
}
pub fn result(b: &mut Builder, result: &c::Result, words: &Words) {
    text(b, Role::Heading { level: 3 }, &crate::shared::chat_row_title(&result.task));
    ending(b, &result.ending, words);
    if let Some(result) = &result.value {
        value(b, result, words);
    }
}
pub fn ending(b: &mut Builder, ending: &c::Ending, words: &Words) {
    let word = match ending {
        c::Ending::Task(value) => match value.as_ref() {
            c::ChipEnding::Done(result) => {
                value_nodes(b, result, words);
                P::Done
            }
            c::ChipEnding::Failed(reason) => {
                document(b, reason);
                P::Failed
            }
            c::ChipEnding::Cancelled { reason, result, .. } => {
                document(b, reason);
                if let Some(result) = result {
                    value_nodes(b, result, words);
                }
                P::Cancelled
            }
        },
        c::Ending::Done => P::Done,
        c::Ending::Failed { .. } => P::Failed,
        c::Ending::Cancelled { .. } | c::Ending::Withdrawn { .. } | c::Ending::Deleted => P::Cancelled,
        c::Ending::Decided { how, .. } => {
            if let Some(how) = how {
                decided(b, words, how);
            }
            return;
        }
    };
    status(b, words, word, &[]);
}
pub fn value_nodes(b: &mut Builder, result: &c::ResultValue, words: &Words) {
    value(b, result, words);
}
#[must_use]
pub fn name(value: &[u8]) -> Hole {
    Hole::Name(skein_lib::bytes::copy_of(value))
}
/// Card phrases and drawing (temper/docs/design/client/view-crates.md, 2.4).
pub trait CardWords {
    #[must_use]
    fn say_card(&self, word: P, holes: &[Hole]) -> Box<[u8]>;
    fn card_text(&self, b: &mut Builder, word: P, holes: &[Hole]);
    fn status(&self, b: &mut Builder, word: P, holes: &[Hole]);
    fn refusal(&self, b: &mut Builder, value: &c::Refusal, text: u32);
    fn outcome(&self, b: &mut Builder, value: &c::Outcome);
    fn ending(&self, b: &mut Builder, value: &c::Ending);
}
impl CardWords for Words {
    fn say_card(&self, word: P, holes: &[Hole]) -> Box<[u8]> {
        words::say(self, word, holes)
    }
    fn card_text(&self, b: &mut Builder, word: P, holes: &[Hole]) {
        phrase(b, self, word, holes);
    }
    fn status(&self, b: &mut Builder, word: P, holes: &[Hole]) {
        status(b, self, word, holes);
    }
    fn refusal(&self, b: &mut Builder, value: &c::Refusal, _text: u32) {
        refusal(b, self, value);
    }
    fn outcome(&self, b: &mut Builder, value: &c::Outcome) {
        outcome(b, self, value);
    }
    fn ending(&self, b: &mut Builder, value: &c::Ending) {
        ending(b, value, self);
    }
}
/// Where a proposal card is drawn. A chat's card heads its title at level 2 and
/// says its kind above it; an inbox card heads it at level 3 under a tag that
/// says the kind already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Chat,
    Inbox,
    Confirmation,
}
impl Place {
    pub(crate) const fn level(self) -> u8 {
        match self {
            Self::Chat | Self::Confirmation => 2,
            Self::Inbox => 3,
        }
    }
    pub(crate) const fn kicker(self) -> bool {
        match self {
            Self::Chat | Self::Confirmation => true,
            Self::Inbox => false,
        }
    }
}
pub fn proposal(b: &mut Builder, page: &c::ReadValue, words: &Words, rows: u32, budgets: c::Budgets) {
    proposal_at(b, page, words, rows, Place::Chat, budgets);
}

/// Project the same proposal where its caller draws it.
pub fn proposal_at(b: &mut Builder, page: &c::ReadValue, words: &Words, rows: u32, place: Place, budgets: c::Budgets) {
    proposal::reason(b, page);
    proposal::facts(b, page, words, rows, place, budgets);
}
pub fn proposal_reason(b: &mut Builder, page: &c::ReadValue) {
    proposal::reason(b, page);
}
pub(crate) fn proposal_facts(
    b: &mut Builder,
    page: &c::ReadValue,
    words: &Words,
    rows: u32,
    place: Place,
    budgets: c::Budgets,
) {
    proposal::facts(b, page, words, rows, place, budgets);
}

pub fn hold(b: &mut Builder, task: u64, value: &c::HoldCategory, words: &Words, budgets: c::Budgets) {
    let phrase = if hides_hold_reason(value, budgets) {
        words.say_card(P::StuckSentence, &[])
    } else {
        hold_phrase(task, value, words, budgets)
    };
    text(b, Role::Paragraph, &phrase);
}

#[must_use]
pub fn hides_hold_reason(value: &c::HoldCategory, budgets: c::Budgets) -> bool {
    budgets == c::Budgets::Off && *value == c::HoldCategory::Budget
}

#[must_use]
pub fn hold_phrase(task: u64, value: &c::HoldCategory, words: &Words, budgets: c::Budgets) -> Box<[u8]> {
    if hides_hold_reason(value, budgets) {
        return words.say(crate::words::Word::Held, &[]);
    }
    let number = temper_client_domain::words::hold_number(task, value);
    words.say_word(jig_client::words::Word::hold(value), number.as_slice())
}

#[must_use]
pub fn proposal_has_rows(page: &c::ReadValue) -> bool {
    proposal::has_rows(page)
}
