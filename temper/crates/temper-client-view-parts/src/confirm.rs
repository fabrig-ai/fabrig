//! The page's deciding controls, their supplied facts, and its one confirmation.
use crate::cards::CardWords as _;
use crate::cards::P;
use crate::{
    bindings::Bindings,
    words::{Word, Words},
};
use alloc::boxed::Box;
use jig_client::{
    Answered, Outcome,
    contract::{ActKind, Admission, Answer, Budgets, Effect, ReadValue, ReleaseEffect},
};
use skein_ui::{Builder, Role, Run};
use temper_client_domain::{
    Domain, acts,
    pages::{Act, inbox::Card, needs},
};
const ACTIONS: [(ActKind, Word); 8] = [
    (ActKind::Accept, Word::Accept),
    (ActKind::Reject, Word::Reject),
    (ActKind::Withdraw, Word::Withdraw),
    (ActKind::Answer, Word::Answer),
    (ActKind::Release, Word::Release),
    (ActKind::LeaveHeld, Word::LeaveHeld),
    (ActKind::Take, Word::Take),
    (ActKind::HandBack, Word::HandBack),
];
fn button(b: &mut Builder, bindings: &mut Bindings, words: &Words, word: Word, act: Act) {
    b.open(Role::Button);
    b.name(&words.say(word, &[]));
    b.bind(bindings.insert(act));
    b.close();
}
pub fn card(b: &mut Builder, root: &Domain, card: &Card, words: &Words, bindings: &mut Bindings, rows: u32) {
    if card.page.is_none() {
        card_controls(b, root, card, words, bindings);
        return;
    }
    let Some(page) = &card.page else { return };
    if crate::common::terminal::shown(root, words) {
        crate::cards::proposal::terminal(b, root, card, words, bindings, rows);
        return;
    }
    crate::cards::proposal_reason(b, page);
    facts(b, page, words, rows, crate::shared::budgets(root));
    let conversation = root.pages().chat().is_some() && words.shell == crate::words::Shell::Browser;
    if conversation {
        b.open(Role::Slot);
    }
    controls(b, root, card, words, bindings);
    if conversation {
        b.close();
    }
}
pub(crate) fn facts(b: &mut Builder, page: &ReadValue, words: &Words, rows: u32, budgets: Budgets) {
    facts_at(b, page, words, rows, crate::cards::Place::Chat, budgets);
}
pub fn facts_at(
    b: &mut Builder,
    page: &ReadValue,
    words: &Words,
    rows: u32,
    place: crate::cards::Place,
    budgets: Budgets,
) {
    crate::cards::proposal_facts(b, page, words, rows, place, budgets);
    if !crate::cards::proposal_has_rows(page) {
        crate::cards::decision(b, words, Some(page), ActKind::Accept, budgets);
    }
}
pub(crate) fn controls(b: &mut Builder, root: &Domain, card: &Card, words: &Words, bindings: &mut Bindings) {
    card_controls(b, root, card, words, bindings);
    if proposal_object(card.object) {
        let name = words.say(Word::ProposalInbox, &[]);
        crate::bindings::link(
            b,
            &name,
            bindings.insert(Act::Go {
                address: temper_client_domain::Address::Inbox {
                    filter: temper_client_domain::address::Filter {
                        kind: Some(temper_client_domain::address::Kind::Proposal),
                        ..temper_client_domain::address::Filter::ALL
                    },
                },
            }),
        );
        b.text(Run::Plain, &name);
        b.close();
    }
}
pub fn card_controls(b: &mut Builder, root: &Domain, card: &Card, words: &Words, bindings: &mut Bindings) {
    controls_at(b, root, card, words, bindings, Controls::Card);
}

pub fn inbox_controls(b: &mut Builder, root: &Domain, card: &Card, words: &Words, bindings: &mut Bindings) {
    controls_at(b, root, card, words, bindings, Controls::Inbox);
}

/// Browser card acts share the terminal's admissions, reasons and outcomes (client/pages/README.md).
pub fn needs_controls(b: &mut Builder, root: &Domain, card: &Card, words: &Words, bindings: &mut Bindings) {
    controls_at(b, root, card, words, bindings, Controls::Needs);
}
pub fn band_controls(b: &mut Builder, root: &Domain, card: &Card, words: &Words, bindings: &mut Bindings) {
    controls_at(b, root, card, words, bindings, Controls::Band);
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Controls {
    Band,
    Card,
    Inbox,
    Needs,
}
fn controls_at(
    b: &mut Builder,
    root: &Domain,
    card: &Card,
    words: &Words,
    bindings: &mut Bindings,
    controls: Controls,
) {
    let needs = controls == Controls::Needs || controls == Controls::Band;
    let escalation = controls == Controls::Inbox && card.group == jig_client::contract::InboxGroup::Escalations;
    let leave_it = escalation || controls == Controls::Needs;
    let sheet = showing(root, card.object);
    if !sheet && let Some(outcome) = &card.outcome {
        outcome_words(b, words, outcome);
        return;
    }
    if !sheet && let Some(progress) = acts::pending(card, root.client()) {
        progress_text(b, words, progress);
        return;
    }
    if card.key.is_some() {
        return;
    }
    let mut first = true;
    for (act, word) in ACTIONS {
        if root.pages().task().is_some() && root.pages().inbox().is_none() && act != ActKind::Release {
            continue;
        }
        let admission = match &card.page {
            Some(page) => jig_client::facts::offer(acts::offers(page), act),
            None if act == ActKind::Withdraw && card.withdraw_unread => Some(&Admission::Allowed),
            None => None,
        };
        let Some(admission) = admission else { continue };
        match admission {
            Admission::Allowed | Admission::Bounded { .. } => {
                let rejecting = act == ActKind::Reject && proposal_object(card.object);
                let answering = act == ActKind::Answer;
                let held_reply = answering_reply(root, card, answering);
                let disclosure = rejecting || answering || (needs && act == ActKind::LeaveHeld);
                if disclosure {
                    b.open(Role::Disclosure);
                    b.name(&words.say(
                        if answering {
                            Word::AnswerInWords
                        } else if act == ActKind::LeaveHeld {
                            if leave_it { Word::NeedsLeaveIt } else { Word::LeaveHeld }
                        } else {
                            Word::Reject
                        },
                        &[],
                    ));
                    let confirming = match root.pages().confirmation() {
                        Some(open) => open.object == card.object && open.act == act,
                        None => false,
                    };
                    if confirming || (held_reply && root.pages().needs().replying(card.object)) {
                        b.state(skein_ui::State::Expanded);
                    }
                }
                if act == ActKind::Answer || act == ActKind::Reject || act == ActKind::LeaveHeld {
                    act_words(b, root, card, words, bindings, answering);
                }
                let word = if (needs || escalation) && act == ActKind::Release {
                    Word::NeedsRelease
                } else if leave_it && act == ActKind::LeaveHeld {
                    Word::NeedsLeaveIt
                } else if rejecting {
                    Word::RejectProposal
                } else {
                    word
                };
                b.open(Role::Button);
                b.name(&words.say(word, &[]));
                let revision = match &card.page {
                    Some(page) => acts::revision(page),
                    None => None,
                };
                let over = if held_reply { needs::reply_excess(root.pages(), root.client(), card) } else { 0 };
                let bind = if held_reply {
                    Act::Needs(needs::Act::SendReply { object: card.object })
                } else {
                    Act::Decide { object: card.object, revision, act }
                };
                b.bind(bindings.insert(bind));
                if over != 0 {
                    b.state(skein_ui::State::Disabled);
                }
                if (needs && (act == ActKind::Accept || act == ActKind::Release))
                    || (root.pages().chat().is_some() && first && act != ActKind::Withdraw)
                {
                    b.style(crate::look::RECOMMENDED);
                }
                first = false;
                b.close();
                crate::common::chat::composer_over(b, words, over);
                if disclosure {
                    b.close();
                }
            }
            Admission::Proposed { to } => {
                words.card_text(b, P::ProposeInstead, &[]);
                crate::cards::recipient(b, words, to);
            }
            Admission::Refused(refusal) => words.refusal(b, refusal, 0),
        }
    }
}

fn answering_reply(root: &Domain, card: &Card, answering: bool) -> bool {
    if answering && root.pages().address().inbox_filter().is_some() {
        return needs::answers_in_words(card);
    }
    false
}

fn act_words(b: &mut Builder, root: &Domain, card: &Card, words: &Words, bindings: &mut Bindings, answering: bool) {
    b.open(Role::TextArea);
    b.name(&words.say(if answering { Word::AnswerWords } else { Word::Reason }, &[]));
    let value = match &card.words {
        Some(words) => words.bytes(),
        None => b"",
    };
    b.value(value, temper_client_domain::pages::shown(root.pages()));
    b.bind(bindings.insert(Act::CardWords { object: card.object, words: Box::default() }));
    b.close();
}

#[must_use]
pub fn showing(root: &Domain, object: jig_client::contract::ObjectKey) -> bool {
    match root.pages().confirmation() {
        Some(open) => open.object == object,
        None => false,
    }
}
/// Each confirmation's sheet (client/root.md, 1.6, The sheet).
struct Sheet {
    title: Word,
    keep: Word,
    does: Word,
}
fn sheet_open(b: &mut Builder, _words: &Words, title: &[u8]) {
    b.open(Role::Dialog);
    b.style(crate::look::CONFIRM);
    b.name(title);
    b.open(Role::Heading { level: 2 });
    b.name(title);
    b.text(Run::Plain, title);
    b.close();
}
fn sheet_why(b: &mut Builder, root: &Domain, words: &Words) {
    let (sent, failed) = if let Some(open) = root.pages().deleting_project() {
        (open.sent, open.failed.as_ref())
    } else if let Some(open) = root.pages().confirmation() {
        (open.sent, open.failed.as_ref())
    } else {
        return;
    };
    if let Some(key) = sent
        && let Some(pending) = root.client().pending(key)
    {
        progress_text(b, words, pending.progress);
    }
    if let Some(outcome) = failed {
        outcome_words(b, words, outcome);
    }
}
fn sheet_acts(b: &mut Builder, bindings: &mut Bindings, words: &Words, sheet: &Sheet) {
    b.open(Role::Slot);
    b.key(skein_ui::Key { owner: crate::look::owner(), kind: 60, a: 0, b: 0 });
    b.style(crate::look::CONFIRM_ACTS);
    b.open(Role::Button);
    b.name(&words.say(sheet.keep, &[]));
    b.bind(bindings.insert(Act::Cancel));
    b.shortcut(skein_ui::Shortcut::ESCAPE);
    b.close();
    b.open(Role::Button);
    b.style(crate::look::CONFIRM_DO);
    b.name(&words.say(sheet.does, &[]));
    b.bind(bindings.insert(Act::Confirm));
    b.close();
    b.close();
}
fn lead(b: &mut Builder, words: &Words, word: Word) {
    b.open(Role::Paragraph);
    words.text(b, word, &[]);
    b.close();
}
pub fn delete_project(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings) {
    let Some(open) = root.pages().deleting_project() else { return };
    let sheet = Sheet { title: Word::DeleteProjectTitle, keep: Word::KeepIt, does: Word::DeleteProject };
    let name = skein_ui::phrases::Hole::Name(open.name.clone());
    sheet_open(b, words, &words.say(sheet.title, core::slice::from_ref(&name)));
    b.open(Role::Paragraph);
    words.text(b, Word::DeleteProjectSays, &[name]);
    b.close();
    sheet_why(b, root, words);
    sheet_acts(b, bindings, words, &sheet);
    b.close();
}
pub fn main(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings, rows: u32) {
    let Some(open) = root.pages().confirmation() else { return };
    if open.act == ActKind::Cancel && root.pages().chat().is_some() {
        close(b, root, words, bindings);
        return;
    }
    if let Some(page) = root.pages().task()
        && open.object == jig_client::contract::ObjectKey::Task(page.number)
        && open.act == ActKind::Cancel
        && let Some(task) = page.document(root.client())
    {
        task_close(b, root, words, bindings, task, page.shape == temper_client_domain::pages::task::Shape::Tracked);
        return;
    }
    if let Some(piece) = root.pages().piece()
        && open.object == jig_client::contract::ObjectKey::Task(piece.number())
        && open.act == ActKind::Cancel
        && let Some(task) = piece.document()
    {
        task_close(b, root, words, bindings, task, task.priority.is_some());
        return;
    }
    let sheet = match open.act {
        ActKind::Accept => Sheet { title: Word::AcceptTitle, keep: Word::NotYet, does: Word::Accept },
        ActKind::Reject => Sheet { title: Word::RejectTitle, keep: Word::KeepIt, does: Word::RejectProposal },
        ActKind::Withdraw => Sheet { title: Word::WithdrawTitle, keep: Word::KeepIt, does: Word::Withdraw },
        ActKind::Release => Sheet { title: Word::ReleaseTitle, keep: Word::KeepHeld, does: Word::NeedsRelease },
        ActKind::Answer
        | ActKind::LeaveHeld
        | ActKind::Take
        | ActKind::HandBack
        | ActKind::Talk
        | ActKind::Leave
        | ActKind::Message
        | ActKind::Amend
        | ActKind::Cancel
        | ActKind::Stop
        | ActKind::Move
        | ActKind::PassUp
        | ActKind::Reorder
        | ActKind::Seen
        | ActKind::EditNote
        | ActKind::DeleteNote
        | ActKind::Adopt
        | ActKind::ChangePolicy
        | ActKind::Rename
        | ActKind::RemoveProject
        | ActKind::SetRoles
        | ActKind::MakeService
        | ActKind::SetPool => return,
    };
    let Some(cards) = root.pages().cards() else { return };
    for card in cards {
        if card.object != open.object {
            continue;
        }
        if open.act == ActKind::Withdraw {
            sheet_open(b, words, &words.say(sheet.title, &[]));
            sheet_why(b, root, words);
            sheet_acts(b, bindings, words, &sheet);
            b.close();
            return;
        }
        let Some(page) = &card.page else { return };
        sheet_open(b, words, &words.say(sheet.title, &[]));
        let budgets = crate::shared::budgets(root);
        crate::cards::proposal_at(b, page, words, rows, crate::cards::Place::Confirmation, budgets);
        if open.act != ActKind::Accept || !crate::cards::proposal_has_rows(page) {
            crate::cards::decision(b, words, Some(page), open.act, budgets);
        }
        if let Some(reason) = &card.words {
            b.open(Role::Paragraph);
            b.text(Run::Plain, reason.bytes());
            b.close();
        }
        sheet_why(b, root, words);
        if let Some(Effect::Release(effect)) = jig_client::facts::effect(acts::offers(page), open.act)
            && *effect == ReleaseEffect::Uncertain
        {
            b.open(Role::Slot);
            b.key(skein_ui::Key { owner: crate::look::owner(), kind: 61, a: 0, b: 0 });
            b.style(crate::look::CONFIRM_CHOICES);
            button(b, bindings, words, Word::Again, Act::Again { again: true });
            button(b, bindings, words, Word::DoNotRepeat, Act::Again { again: false });
            b.close();
        }
        sheet_acts(b, bindings, words, &sheet);
        b.close();
        return;
    }
}

fn task_close(
    b: &mut Builder,
    root: &Domain,
    words: &Words,
    bindings: &mut Bindings,
    task: &jig_client::contract::Task,
    goal: bool,
) {
    let sheet = if goal {
        Sheet { title: Word::GoalCloseTitle, keep: Word::KeepIt, does: Word::CloseGoal }
    } else {
        Sheet { title: Word::CloseTaskTitle, keep: Word::KeepIt, does: Word::CloseTask }
    };
    sheet_open(b, words, &words.say(sheet.title, &[]));
    lead(b, words, Word::CloseCannotReopen);
    if goal {
        lead(b, words, Word::GoalCloseStays);
    } else {
        fates(b, task, &[], Word::WhatClosingDoes, words, bindings);
    }
    sheet_why(b, root, words);
    sheet_acts(b, bindings, words, &sheet);
    b.close();
}

pub fn progress_text(b: &mut Builder, words: &Words, progress: jig_client::Progress) {
    crate::cards::progress(b, words, progress);
}

fn close(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings) {
    use jig_client::contract::Ask;
    let Some(chat) = root.pages().chat() else { return };
    let Some(Ask::Compound { operations, .. }) = &chat.closing else { return };
    let sheet = if chat.restarting {
        Sheet { title: Word::StartOverTitle, keep: Word::KeepGoing, does: Word::StartOver }
    } else {
        Sheet { title: Word::CloseTitle, keep: Word::KeepIt, does: Word::CloseChat }
    };
    sheet_open(b, words, &words.say(sheet.title, &[]));
    lead(b, words, if chat.restarting { Word::StartOverQuestion } else { Word::CloseCannotReopen });
    if let Some(task) = chat.task(root.client()) {
        fates(b, task, operations.as_slice(), Word::WhatClosingDoes, words, bindings);
    }
    sheet_why(b, root, words);
    sheet_acts(b, bindings, words, &sheet);
    b.close();
}
fn run_live(task: &jig_client::contract::Task) -> bool {
    use jig_client::contract::{ChipPhase, ChipPhaseFacts, RunStage};
    let stage = match task.chip.details.as_ref() {
        ChipPhaseFacts { phase: ChipPhase::Active(stage), .. } => Some(stage),

        ChipPhaseFacts { .. } => None,
    };
    match stage {
        Some(RunStage::Claimed { .. } | RunStage::Running { .. }) => true,
        Some(RunStage::Idle | RunStage::Due | RunStage::Preparing | RunStage::BackingOff { .. }) | None => false,
    }
}
pub fn fates(
    b: &mut Builder,
    task: &jig_client::contract::Task,
    operations: &[jig_client::contract::Operation],
    name: Word,
    words: &Words,
    bindings: &mut Bindings,
) {
    use jig_client::contract::Operation;
    use skein_ui::phrases::Hole;
    let mut delegates = 0_u32;
    for operation in operations {
        match operation {
            Operation::Cancel { task: number, .. } | Operation::Move { task: number, .. }
                if *number != task.chip.task =>
            {
                delegates = delegates.saturating_add(1);
            }
            Operation::Cancel { .. }
            | Operation::Move { .. }
            | Operation::Message { .. }
            | Operation::Amend { .. }
            | Operation::Release { .. }
            | Operation::Stop { .. } => {}
        }
    }
    let impact = match jig_client::facts::effect(task.acts.as_slice(), ActKind::Cancel) {
        Some(Effect::Cancel(impact)) => Some(impact),
        Some(Effect::Release(_) | Effect::Move { .. }) | None => None,
    };
    let below = match impact {
        Some(impact) => impact
            .tasks
            .waiting
            .saturating_add(impact.tasks.running)
            .saturating_add(impact.tasks.held)
            .saturating_add(impact.tasks.closing)
            .saturating_sub(delegates),
        None => 0,
    };
    let proposals = match impact {
        Some(impact) => impact.proposals,
        None => 0,
    };
    let run = run_live(task);
    if !run && delegates == 0 && below == 0 && proposals == 0 {
        return;
    }
    b.open(Role::List);
    b.style(crate::look::CONFIRM_FATES);
    b.name(&words.say(name, &[]));
    if run {
        let mut grace = None;
        for operation in operations {
            match operation {
                Operation::Cancel { task: number, grace: value, .. } if *number == task.chip.task => grace = *value,
                Operation::Cancel { .. }
                | Operation::Move { .. }
                | Operation::Message { .. }
                | Operation::Amend { .. }
                | Operation::Release { .. }
                | Operation::Stop { .. } => {}
            }
        }
        b.open(Role::Item);
        match grace {
            Some(grace) if grace.as_nanos() % 1_000_000_000 == 0 => {
                words.text(b, Word::CloseGrace, &[Hole::Span(grace)]);
            }
            Some(grace) => words.text(b, Word::CloseGraceNanos, &[Hole::Number(grace.as_nanos())]),
            None => words.text(b, Word::CloseRunNow, &[]),
        }
        b.close();
    }
    for operation in operations {
        match operation {
            Operation::Cancel { task: number, .. } if *number != task.chip.task => {
                delegate(b, task, *number, true, words, bindings);
            }
            Operation::Move { task: number, .. } => delegate(b, task, *number, false, words, bindings),
            Operation::Cancel { .. }
            | Operation::Message { .. }
            | Operation::Amend { .. }
            | Operation::Release { .. }
            | Operation::Stop { .. } => {}
        }
    }
    for (count, one, many) in
        [(below, Word::TasksBelowOne, Word::TasksBelow), (proposals, Word::ProposalWithdrawn, Word::ProposalsWithdrawn)]
    {
        if count != 0 {
            b.open(Role::Item);
            if count == 1 {
                words.text(b, one, &[]);
            } else {
                words.text(b, many, &[Hole::Number(u64::from(count))]);
            }
            b.close();
        }
    }
    b.open(Role::Item);
    words.text(b, Word::EffectsWithdrawn, &[]);
    b.close();
    b.close();
}
fn delegate(
    b: &mut Builder,
    parent: &jig_client::contract::Task,
    task: u64,
    cancel: bool,
    words: &Words,
    bindings: &mut Bindings,
) {
    use jig_client::shapes::Fate;
    use skein_ui::phrases::Hole;
    let mut title = b"".as_slice();
    for delegate in &parent.delegates {
        if delegate.chip.task == task {
            title = crate::common::chat::display_title(&delegate.chip);
        }
    }
    b.open(Role::Item);
    b.key(crate::common::inbox::card_key(jig_client::contract::ObjectKey::Task(task)));
    b.open(Role::Text);
    b.run(Run::Strong, &words.say(Word::DelegateNumber, &[Hole::Number(task)]));
    let fate = words.say(
        if cancel { Word::DelegateCancel } else { Word::DelegateMove },
        &[Hole::Name(crate::common::chat::row_title(title))],
    );
    b.run(Run::Plain, if title.is_empty() { fate.get(1..).expect("fate starts with a space") } else { &fate });
    b.close();
    button(
        b,
        bindings,
        words,
        if cancel { Word::TakeInstead } else { Word::CancelInstead },
        Act::DelegateFate { task, fate: if cancel { Fate::Move } else { Fate::Cancel } },
    );
    b.close();
}

fn proposal_object(object: jig_client::contract::ObjectKey) -> bool {
    use jig_client::contract::ObjectKey;
    match object {
        ObjectKey::Proposal(_) => true,
        ObjectKey::Task(_)
        | ObjectKey::Words { .. }
        | ObjectKey::Question { .. }
        | ObjectKey::Escalation(_)
        | ObjectKey::PersonTask(_)
        | ObjectKey::Result(_)
        | ObjectKey::Note { .. } => false,
    }
}

/// A held answer refused on its card (temper/docs/design/client/pages/needs-you-state.md, 1).
pub fn answer_refusal(b: &mut Builder, words: &Words, outcome: &Outcome) {
    feedback(b, &crate::shared::answer_feedback(outcome, words));
}

/// An answer returned to a card (temper/docs/design/client/pages/README.md).
pub fn outcome_words(b: &mut Builder, words: &Words, outcome: &Outcome) {
    if let Outcome::Answered(Answered::Jig(Answer::Done(value))) = outcome {
        words.outcome(b, value);
    } else if let Some(line) = crate::shared::outcome_feedback(outcome, words, true) {
        feedback(b, &line);
    }
}

/// Accept's two acts use the terminal's list; an uncertain effect keeps its sheet.
#[must_use]
pub fn terminal_confirms(root: &Domain) -> bool {
    let Some(open) = root.pages().confirmation() else { return false };
    if open.act != ActKind::Accept || root.pages().chat().is_none() {
        return false;
    }
    let Some(cards) = root.pages().cards() else { return false };
    for card in cards {
        if card.object == open.object
            && let Some(page) = &card.page
        {
            return jig_client::facts::effect(acts::offers(page), open.act)
                != Some(&Effect::Release(ReleaseEffect::Uncertain));
        }
    }
    false
}
pub fn terminal_list(b: &mut Builder, root: &Domain, words: &Words, bindings: &mut Bindings) -> bool {
    if !terminal_confirms(root) || root.pages().confirmation().expect("Accept list").sent.is_some() {
        return false;
    }
    b.open(Role::Menu);
    b.style(crate::look::TERMINAL_CHOICES);
    let head = words.say(Word::AcceptTitle, &[]);
    b.name(&head);
    b.state(skein_ui::State::Options);
    b.open(Role::Text);
    b.style(crate::look::TERMINAL_HEAD);
    b.name(&head);
    b.text(Run::Plain, &head);
    b.close();
    sheet_why(b, root, words);
    for (word, act) in [(Word::Accept, Act::Confirm), (Word::NotYet, Act::Cancel)] {
        b.open(Role::MenuItem);
        b.name(&words.say(word, &[]));
        b.bind(bindings.insert(act));
        if word == Word::NotYet {
            b.shortcut(skein_ui::Shortcut::ESCAPE);
        }
        b.close();
    }
    b.close();
    true
}

/// Feedback keeps its status and explanatory paragraph (temper/docs/design/client/pages/README.md).
pub fn feedback(b: &mut Builder, line: &crate::shared::Feedback) {
    b.open(Role::Status);
    if line.refused {
        b.style(crate::look::REFUSAL);
    }
    b.name(&line.head);
    b.text(Run::Plain, &line.head);
    b.close();
    if let Some(after) = &line.after {
        crate::cards::text(b, Role::Paragraph, after);
    }
}
