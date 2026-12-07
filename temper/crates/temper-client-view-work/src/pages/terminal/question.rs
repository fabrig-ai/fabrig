//! A waiting chat shares Needs you's question and answer (temper/docs/design/client/pages/README.md).
use super::{Act, Bindings, Builder, Domain, Role, Run, State, Words, look};
use crate::words::Word;
use jig_client::contract::ObjectKey;
use temper_client_domain::pages::needs;

pub(super) fn under(b: &mut Builder, root: &Domain, w: &Words, bindings: &mut Bindings) -> bool {
    let Some(question) = crate::shared::question(root, w) else { return false };
    let inline = match question.object {
        ObjectKey::PersonTask(_) => true,
        ObjectKey::Question { .. }
        | ObjectKey::Words { .. }
        | ObjectKey::Proposal(_)
        | ObjectKey::Escalation(_)
        | ObjectKey::Task(_)
        | ObjectKey::Result(_)
        | ObjectKey::Note { .. } => false,
    };
    b.open(Role::Slot);
    b.open(Role::Text);
    b.style(look::TERMINAL_HEAD);
    b.name(&question.head);
    b.text(Run::Plain, &question.head);
    b.close();
    if question.choices.is_empty() && !inline {
        let name = super::say(w, super::T::AnswerInNeeds);
        crate::bindings::link(b, &name, bindings.insert(Act::Needs(needs::Act::Open { object: question.object })));
        b.text(Run::Plain, &name);
        b.close();
    } else {
        b.open(Role::Menu);
        b.style(look::TERMINAL_CHOICES);
        b.name(&question.head);
        b.state(State::Options);
        for first in [true, false] {
            for (index, choice) in question.choices.iter().enumerate() {
                let selected = Some(index) == question.primary;
                if first != (inline && selected) {
                    continue;
                }
                b.open(Role::MenuItem);
                b.name(&choice.words);
                if selected {
                    b.state(State::Selected);
                }
                if choice.recommended {
                    b.description(&w.say(Word::NeedsRecommended, &[]));
                }
                b.bind(
                    bindings.insert(Act::Needs(needs::Act::Choose {
                        object: question.object,
                        words: choice.words.clone(),
                    })),
                );
                b.close();
            }
        }
        b.open(Role::MenuItem);
        if inline {
            b.name(&w.say(Word::HomeCardTell, &[]));
            b.bind(bindings.insert(Act::Needs(needs::Act::OpenReply { object: question.object })));
        } else {
            b.name(&w.say(Word::NeedsLater, &[]));
            b.bind(bindings.insert(Act::Needs(needs::Act::Later { object: question.object })));
        }
        b.close();
        b.close();
    }
    if inline
        && root.pages().needs().replying(question.object)
        && let Some(inbox) = root.pages().inbox()
    {
        for card in &inbox.cards {
            if card.object == question.object {
                super::super::needs::tell(b, root, card, w, bindings, false);
                break;
            }
        }
    }
    if let Some(outcome) = root.pages().needs().refused(question.object) {
        crate::confirm::answer_refusal(b, w, outcome);
    }
    b.close();
    true
}
