//! Result contracts and unread replies (client/domain/objects.md, section 8).
use crate::JigBindings;
use crate::words::phrases::jig::JigPhrase;
use crate::words::{Words, name};
use skein_ui::phrases::Hole;
use skein_ui::{Builder, Role, Run};

use crate::{
    Borrowed,
    state::{
        action::Act,
        objects::{Object, result::facts as document},
    },
};
use jig_client::contract::{Result as ResultDocument, ResultValue};
use skein_lib::Id;
/// Build a result's shared card and all its contract payloads.
pub fn result(
    b: &mut Builder,
    client: &Borrowed<'_>,
    object: Id<Object>,
    place: &super::Place,
    words: &Words,
    bindings: &mut JigBindings,
) -> bool {
    let text_limit = bindings.text_limit();
    let Some(fact) = client.objects().get(object) else {
        return false;
    };
    let Some(document) = document(&fact) else {
        return false;
    };
    let title = words.say(JigPhrase::Result, &[]);
    if !super::open(b, client, object, place, &title, words, bindings) {
        return false;
    }
    facts(b, client, document, words, bindings);
    super::common::answer(b, &fact, words, text_limit);
    super::common::acts(b, &fact.card, &document.acts, object, words, bindings);
    super::close(b);
    true
}
/// Render passive input results side by side without duplicating their domain objects.
pub fn facts(
    b: &mut Builder,
    client: &Borrowed<'_>,
    facts: &ResultDocument,
    words: &Words,
    bindings: &mut JigBindings,
) {
    b.open(Role::Region);
    let title = words.say(JigPhrase::ChipNumber, &[Hole::Number(facts.task.task), name(facts.task.title.bytes())]);
    b.name(&title);
    super::chip::chip(b, client, &facts.task, words, bindings);
    words.ending(b, &facts.ending);
    match facts.at {
        Some(at) => words.wall(b, at),
        None => words.text(b, JigPhrase::ResultTimeUnknown, &[]),
    }
    if let Some(details) = &facts.details {
        crate::tree::fragments::result::render(b, client, details, words, bindings);
    }
    if let Some(value) = &facts.value {
        value_nodes(b, client, value, words, bindings);
    }
    b.close();
}
/// The whole result vocabulary, including connector slots and follow-up chips.
pub fn value_nodes(
    b: &mut Builder,
    client: &Borrowed<'_>,
    value: &ResultValue,
    words: &Words,
    bindings: &mut JigBindings,
) {
    let bound = bindings.text_limit();
    match value {
        ResultValue::Report(text) | ResultValue::Words(text) => {
            crate::tree::fragments::document_text::markdown(b, text, words);
        }
        ResultValue::OwnerVerdict { verdict, words: explanation, fields } => {
            verdict_payload(b, *verdict, explanation, fields, words, bound);
        }
        ResultValue::Verdict { verdict, words: explanation, fields, tasks, proposal } => {
            verdict_payload(b, *verdict, explanation, fields, words, bound);
            for task in tasks {
                super::chip::chip(b, client, task, words, bindings);
            }
            if let Some(key) = proposal
                && let Some(id) = client.objects().find(jig_client::contract::ObjectKey::Proposal(*key))
            {
                super::card(b, client, id, &super::Place::Conversation, words, bindings);
            }
        }
        ResultValue::Connector { summary, part } => {
            crate::tree::fragments::document_text::markdown(b, summary, words);
            super::common::part(b, part, words, bindings);
        }
        ResultValue::Change { kind, part, words: explanation } => {
            words.text(b, JigPhrase::ChangeResultKind, &[Hole::Number(u64::from(*kind))]);
            crate::tree::fragments::document_text::markdown(b, explanation, words);
            crate::tree::fragments::proposed_task::part(b, part, words, bindings);
        }
        ResultValue::Choice { option, by, reason } => {
            words.text(b, JigPhrase::ChoiceResult, &[Hole::Number(u64::from(*option)), name(by.name.bytes())]);
            crate::tree::fragments::document_text::markdown(b, reason, words);
        }
        ResultValue::Failure(reason) => {
            words.text(b, JigPhrase::Word(jig_client::words::Word::Phase(jig_client::contract::Phase::Failed)), &[]);
            crate::tree::fragments::document_text::markdown(b, reason, words);
        }
        ResultValue::Approved { state, words: explanation } => {
            words.text(b, JigPhrase::ApprovalExpected, &[]);
            plain_field(b, state, bound);
            if let Some(explanation) = explanation {
                crate::tree::fragments::document_text::markdown(b, explanation, words);
            }
        }
    }
}
fn verdict_payload(
    b: &mut Builder,
    verdict: u32,
    explanation: &jig_client::contract::DocumentText,
    fields: &skein_lib::List<jig_client::contract::ResultField>,
    words: &Words,
    bound: u32,
) {
    words.text(b, JigPhrase::Verdict, &[Hole::Number(u64::from(verdict))]);
    crate::tree::fragments::document_text::markdown(b, explanation, words);
    for field in fields {
        plain_field(b, &field.name, bound);
        if field.value.len() <= skein_lib::length::usize_of(bound) {
            skein_ui::markdown::read(&field.value, 2, b);
        } else {
            crate::words::literal_segment::render_bounded(b, &field.value, bound);
        }
    }
}
fn plain_field(b: &mut Builder, field: &[u8], bound: u32) {
    if field.len() <= skein_lib::length::usize_of(bound) {
        b.text(Run::Plain, field);
    } else {
        crate::words::literal_segment::render_bounded(b, field, bound);
    }
}
/// A reply opens the chat at its domain-kept first unread reply position.
pub fn reply(
    b: &mut Builder,
    client: &Borrowed<'_>,
    object: Id<Object>,
    place: &super::Place,
    words: &Words,
    bindings: &mut JigBindings,
) -> bool {
    let Some(fact) = client.objects().get(object) else {
        return false;
    };
    let Some(reply) = &fact.reply else {
        return false;
    };
    let title = words.say(JigPhrase::Reply, &[]);
    if !super::open(b, client, object, place, &title, words, bindings) {
        return false;
    }
    match &fact.body {
        Some(crate::state::objects::Body::Chip(chip)) => super::chip::chip(b, client, chip, words, bindings),
        Some(crate::state::objects::Body::Task(task)) => super::chip::chip(b, client, &task.chip, words, bindings),
        Some(
            crate::state::objects::Body::Ended(_)
            | crate::state::objects::Body::Proposal(_)
            | crate::state::objects::Body::Escalation(_)
            | crate::state::objects::Body::Words(_)
            | crate::state::objects::Body::Question(_)
            | crate::state::objects::Body::PersonTask(_)
            | crate::state::objects::Body::Result(_)
            | crate::state::objects::Body::Note { .. },
        )
        | None => words.text(b, JigPhrase::ContextTask, &[Hole::Number(reply.chat)]),
    }
    crate::tree::fragments::document_text::plain(b, &reply.first_words, words);
    crate::tree::frame::control(
        b,
        words,
        bindings,
        Role::Link,
        JigPhrase::FirstUnread,
        &[Hole::Number(reply.first_unread)],
        Act::OpenChat { task: reply.chat },
    );
    super::close(b);
    true
}
