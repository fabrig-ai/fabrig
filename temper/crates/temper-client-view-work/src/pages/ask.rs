//! Shared card words and parts (temper/docs/design/client/pages/README.md).
pub use crate::common::ask::{Asked, Kind, need_kind, question, read, title_in_from};
use crate::common::ask::{person_in_words, read_parts};
use crate::{
    bindings::Bindings,
    look,
    words::{Shell, TimeForm, Times, Word, Words},
};
use alloc::boxed::Box;
use jig_client::contract::ReadValue;
use skein_ui::{Builder, Role, Run, phrases::Hole};
use temper_client_domain::{
    Address,
    pages::{Act, inbox::Card, needs},
};

pub(crate) fn from_name(need: needs::Need<'_>, title: &[u8]) -> Box<[u8]> {
    if let needs::Need::Follow { .. } = need {
        return title.into();
    }
    let title = crate::common::chat::row_title(title);
    if let needs::Need::Card(card) = need
        && let Some(task) = card.document()
        && let Some(lineage) = temper_client_domain::milestones::lineage(task)
    {
        let milestone = crate::common::chat::row_title(lineage.milestone.title.bytes());
        let goal = crate::common::chat::row_title(lineage.goal.title.bytes());
        let prefix = skein_lib::bytes::concat(&[&milestone, " › ".as_bytes(), &goal]);
        return if task.chip.task == lineage.goal.task {
            prefix
        } else {
            skein_lib::bytes::concat(&[&prefix, " › ".as_bytes(), &title])
        };
    }
    title
}
pub(crate) fn from_title(
    b: &mut Builder,
    need: needs::Need<'_>,
    title: &[u8],
    source: Option<u64>,
    bindings: &mut Bindings,
    linked: bool,
) {
    if let needs::Need::Card(card) = need
        && let Some(from) = &card.from_project
    {
        if let Some(part) = &from.part
            && let Some(milestone) = &part.milestone
            && let Some(goal) = &part.goal
            && source.is_some()
            && !person_question_is_goal(card, goal.task)
        {
            from_link(b, &milestone.title, Some(milestone.task), bindings, linked, true);
            b.text(Run::Plain, " › ".as_bytes());
            from_link(b, &goal.title, Some(goal.task), bindings, linked, false);
            if source == Some(goal.task) {
                return;
            }
            b.text(Run::Plain, " › ".as_bytes());
        }
        from_link(b, title, source, bindings, linked, false);
        return;
    }
    if let needs::Need::Card(card) = need
        && let Some(task) = card.document()
        && let Some(lineage) = temper_client_domain::milestones::lineage(task)
    {
        from_link(b, lineage.milestone.title.bytes(), Some(lineage.milestone.task), bindings, linked, true);
        b.text(Run::Plain, " › ".as_bytes());
        from_link(b, lineage.goal.title.bytes(), Some(lineage.goal.task), bindings, linked, false);
        if task.chip.task == lineage.goal.task {
            return;
        }
        b.text(Run::Plain, " › ".as_bytes());
    }
    if let needs::Need::Follow { .. } = need {
        draw_from_link(b, title, source, bindings, linked, false);
    } else {
        from_link(b, title, source, bindings, linked, false);
    }
}
fn person_question_is_goal(card: &Card, goal: u64) -> bool {
    if let Some(person) = person_in_words(card) {
        return person.task.task == goal;
    }
    false
}
fn from_link(
    b: &mut Builder,
    title: &[u8],
    source: Option<u64>,
    bindings: &mut Bindings,
    linked: bool,
    milestone: bool,
) {
    draw_from_link(b, &crate::common::chat::row_title(title), source, bindings, linked, milestone);
}
fn draw_from_link(
    b: &mut Builder,
    title: &[u8],
    source: Option<u64>,
    bindings: &mut Bindings,
    linked: bool,
    milestone: bool,
) {
    if linked && let Some(task) = source {
        crate::bindings::link(b, title, bindings.insert(Act::Go { address: Address::Task { task } }));
        if milestone {
            b.style(look::MS_FROM);
        }
    } else {
        b.open(Role::Text);
    }
    b.text(Run::Plain, title);
    b.close();
}

pub(crate) fn bounded<'a>(card: &'a Card, w: &Words) -> Asked<'a> {
    read_parts(card, w, false)
}
pub(crate) fn primary_first(asked: &mut Asked<'_>) {
    if let Some(parsed) = &mut asked.parsed
        && let Some(primary) = parsed.primary()
    {
        parsed.choices.get_mut(..=primary).expect("primary is a choice").rotate_right(1);
    }
}
/// Context, evidence and the way to finish reading a cut question (client/pages/README.md).
pub(crate) fn whole_parts(b: &mut Builder, asked: &Asked<'_>, w: &Words, bindings: &mut Bindings) {
    if let Some(parsed) = &asked.parsed {
        if !parsed.context.is_empty() {
            text(b, Role::Paragraph, &parsed.context, look::ASK_CONTEXT);
        }
        if let Some(saw) = &parsed.saw {
            b.open(Role::Disclosure);
            b.style(look::ASK_SAW);
            b.name(&w.say(Word::NeedsSaw, &[]));
            text(b, Role::Paragraph, saw, look::ASK_CONTEXT);
            b.close();
        }
    }
    if asked.cut {
        b.open(Role::Paragraph);
        b.style(look::ASK_CONTEXT);
        b.text(Run::Plain, &w.say(Word::NeedsCut, &[]));
        b.text(Run::Plain, b" ");
        if let Some(task) = asked.source {
            link(b, bindings, &w.say(Word::NeedsCutRest, &[]), Address::Task { task });
        }
        b.close();
    }
}

#[must_use]
pub fn card_kind(card: &Card) -> Word {
    if person_in_words(card).is_some() { Word::HomeQuestion } else { need_kind(card.group) }
}
pub(crate) fn need_when(card: &Card, w: &Words, times: &mut Times) -> Box<[u8]> {
    need_when_at(card, None, w, times)
}
pub(super) fn need_when_at(
    card: &Card,
    row: Option<&jig_client::contract::InboxEntry>,
    w: &Words,
    times: &mut Times,
) -> Box<[u8]> {
    let kind = w.say(when_kind(card), &[]);
    match super::inbox::card_since(card, row) {
        Some(since) => crate::accounts::words::join(&[
            &kind,
            &w.say(Word::ToolSeparator, &[]),
            &times.say(w, TimeForm::Span, since),
        ]),
        None => kind,
    }
}
pub(super) fn when_kind(card: &Card) -> Word {
    if let Some(ReadValue::Escalation(held)) = &card.page
        && let Some(hold) = &held.task.hold
        && hold.reason == jig_client::contract::HoldCategory::Budget
    {
        Word::NeedsKindFunds
    } else {
        card_kind(card)
    }
}
#[must_use]
pub fn answered_label(w: &Words, label: &needs::Label) -> Box<[u8]> {
    match label {
        needs::Label::Choice(words) => words.clone(),
        needs::Label::Reply(words) => w.say(Word::AnsweredReply, &[Hole::Name(words.clone())]),
        needs::Label::Backlog => w.say(Word::FindingBacklog, &[]),
    }
}
pub(crate) fn answered_lines(b: &mut Builder, lines: &[&needs::Answered], w: &Words, bindings: &mut Bindings) {
    for line in lines {
        b.open(Role::Slot);
        b.style(look::ANSWERED);
        let task = match line.subject {
            needs::Subject::Object(object) => super::inbox::source_task(object),
            needs::Subject::Finding(_) => None,
        };
        let title = if line.title.is_empty() {
            match task {
                Some(task) => w.say(Word::Task, &[Hole::Number(task)]),
                None => w.say(Word::HomeQuestion, &[]),
            }
        } else {
            crate::common::chat::row_title(&line.title)
        };
        if w.shell == Shell::Terminal {
            b.open(Role::Paragraph);
        }
        b.open(Role::Text);
        if let Some(task) = task {
            link(b, bindings, &title, Address::Task { task });
        } else {
            b.text(Run::Plain, &title);
        }
        b.text(Run::Plain, if w.shell == Shell::Terminal { b": " } else { b":" });
        b.close();
        text(b, Role::Text, &answered_label(w, &line.label), look::ANSWERED_LABEL);
        if w.shell == Shell::Terminal {
            b.close();
        }
        if line.held() {
            button(
                b,
                bindings,
                &w.say(Word::ToastUndo, &[]),
                Act::Needs(needs::Act::Undo { subject: line.subject }),
                look::ANSWERED_UNDO,
            );
        }
        b.close();
    }
}
pub(crate) fn text(b: &mut Builder, role: Role, words: &[u8], style: skein_ui::Style) {
    b.open(role);
    b.style(style);
    b.name(words);
    b.text(Run::Plain, words);
    b.close();
}
pub(crate) fn button(b: &mut Builder, bindings: &mut Bindings, words: &[u8], act: Act, style: skein_ui::Style) {
    b.open(Role::Button);
    b.style(style);
    b.name(words);
    b.bind(bindings.insert(act));
    b.close();
}
pub(crate) fn link(b: &mut Builder, bindings: &mut Bindings, words: &[u8], address: Address) {
    crate::bindings::link(b, words, bindings.insert(Act::Go { address }));
    b.text(Run::Plain, words);
    b.close();
}
