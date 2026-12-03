//! Calls fold only input/result detail; made objects stay live as cards (view.md, 9).
use crate::words::Words;
use crate::words::phrases::jig::JigPhrase;
use crate::{JigBindings, tree::cards};
use jig_client::words::{StatusWord, Word};
use skein_lib::{bytes::utf8_prefix, usize_of};
use skein_ui::phrases::Hole;
use skein_ui::{Builder, Role, Run, State};

use crate::{Borrowed, state::action::Act};
use jig_client::contract::{Call, CurrentCall, LiveCall, TurnName};
use jig_client::thread::{CallName, Fold};
pub(super) fn call(
    b: &mut Builder,
    client: &Borrowed<'_>,
    turn: TurnName,
    call: &Call,
    words: &Words,
    bindings: &mut JigBindings,
    live: bool,
) {
    // Live fields can be wider than the view; committed turns have already been sized.
    let bytes = if live { usize_of(bindings.text_limit()) } else { usize::MAX };
    let rows = if live { usize_of(client.client.domain_limits().rows) } else { usize::MAX };
    let tool = utf8_prefix(call.tool.bytes(), bytes);
    let mut cut = tool.len() != call.tool.bytes().len();
    let name = CallName { attempt: turn.attempt, turn: turn.number, call: call.number };
    let open = client.conversation().fold(name) == Fold::Open;
    b.open(Role::Region);
    b.name(tool);
    words.text(b, JigPhrase::CallNumber, &[Hole::Number(call.number)]);
    words.text(b, JigPhrase::Word(Word::Status(StatusWord::Tool)), &[crate::words::name(tool)]);
    words.text(
        b,
        if call.failed {
            JigPhrase::CallFailed
        } else if call.outcome.is_some() {
            JigPhrase::CallCompleted
        } else {
            JigPhrase::CallPending
        },
        &[],
    );
    let outcome = match &call.outcome {
        Some(summary) => {
            let shown = utf8_prefix(summary.bytes(), bytes);
            cut |= shown.len() != summary.bytes().len();
            b.text(Run::Plain, shown);
            Some(shown)
        }
        None => None,
    };
    let label = words.say(if open { JigPhrase::FoldCall } else { JigPhrase::OpenCall }, &[crate::words::name(tool)]);
    b.open(Role::Button);
    b.name(&label);
    if open {
        b.state(State::Expanded);
    }
    b.bind(bindings.insert(crate::JigMeaning::Action(Act::FoldCall { name, open: !open })));
    b.close();
    if open {
        let input = utf8_prefix(call.input.bytes(), bytes);
        cut |= input.len() != call.input.bytes().len();
        b.text(Run::Code, input);
        if let Some(result) = outcome {
            b.text(Run::Plain, result);
        }
    }
    for (index, object) in call.objects.iter().enumerate() {
        if index == rows {
            cut = true;
            break;
        }
        if let Some(id) = client.objects().find(*object) {
            cards::card(b, client, id, &cards::Place::Conversation, words, bindings);
        } else {
            words.status(b, JigPhrase::LoadingObject, &[]);
        }
    }
    for part in &call.parts {
        cards::common::part(b, part, words, bindings);
    }
    if cut {
        words.status(b, JigPhrase::TurnCut, &[]);
    }
    b.close();
}

pub(super) fn live(
    b: &mut Builder,
    client: &Borrowed<'_>,
    turn: TurnName,
    value: &LiveCall,
    words: &Words,
    bindings: &mut JigBindings,
) {
    match value {
        LiveCall::Decoded(value) => call(b, client, turn, value, words, bindings, true),
        LiveCall::Raw(value) => raw(b, client, value, words, bindings),
    }
}
pub(super) fn raw(
    b: &mut Builder,
    client: &Borrowed<'_>,
    call: &CurrentCall,
    words: &Words,
    bindings: &mut JigBindings,
) {
    let open = client.conversation().current_fold(&call.identity) == Fold::Open;
    b.open(Role::Region);
    let region = words
        .book()
        .say(words.language(), crate::words::live_call_words::LiveCallPhrase::ObservedCurrentCall.id(), &[])
        .expect("checked observed call label")
        .text;
    b.name(&region);
    crate::words::literal_segment::render(b, call.identity.id.bytes());
    if let Some(began) = call.began {
        words.wall(b, began);
    }
    crate::words::literal_segment::render(b, call.tool.bytes());
    let phrase = if open {
        crate::words::live_call_words::LiveCallPhrase::FoldCurrentCallInput
    } else {
        crate::words::live_call_words::LiveCallPhrase::OpenCurrentCallInput
    };
    let label = words.book().say(words.language(), phrase.id(), &[]).expect("checked live input control").text;
    b.open(Role::Button);
    b.name(&label);
    if open {
        b.state(State::Expanded);
    }
    b.bind(
        bindings
            .insert(crate::JigMeaning::Action(Act::FoldCurrentCall { identity: call.identity.clone(), open: !open })),
    );
    b.close();
    let mut cut = call.cut;
    if open {
        let input = utf8_prefix(call.input.bytes(), usize_of(bindings.text_limit()));
        crate::words::literal_segment::render(b, input);
        cut |= input.len() != call.input.bytes().len();
    }
    if cut {
        words.status(b, JigPhrase::TurnCut, &[]);
    }
    b.close();
}
