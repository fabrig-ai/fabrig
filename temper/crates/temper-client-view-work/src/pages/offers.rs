//! The web's standing offers (temper/docs/design/client/pages/chat/README.md, 1).
use crate::{
    bindings::Bindings,
    look,
    words::{Word, Words},
};
use skein_ui::{Builder, Key, Role, Run, State};
use temper_client_domain::{
    Domain,
    forge::{TourFocus, words::lossy},
    pages::{
        Act,
        chat::{Accepted, Chat, Copy},
    },
};
use temper_client_view_parts::copy_offers;

pub(super) fn draw(b: &mut Builder, root: &Domain, chat: &Chat, words: &Words, bindings: &mut Bindings) {
    let last = chat.accepts().last();
    let pending = if let Some(last) = last { last.answer == Accepted::Asked } else { false };
    if let Copy::Held(copy) = chat.copy() {
        let standing = copy_offers::standing(copy);
        if !standing.is_empty() {
            b.open(Role::Region);
            let name = words.say(Word::Offers, &[]);
            b.name(&name);
            b.open(Role::List);
            b.style(look::CARDS);
            for (&number, offer) in standing.iter().rev() {
                b.open(Role::Item);
                b.key(Key { owner: look::owner(), kind: 1, a: u64::from(number), b: 0 });
                b.style(look::CARD);
                if super::tour_focus::shown(root, words) == Some(&TourFocus::Offer { chat: chat.task, offer: number }) {
                    b.style(look::PLAYGROUND_RING);
                }
                let label = copy_offers::label(offer, copy_offers::exit_for(copy, offer), words);
                b.open(Role::Paragraph);
                b.text(Run::Plain, &label);
                b.close();
                if let Some(prompt) = &offer.prompt {
                    b.open(Role::Paragraph);
                    b.text(Run::Plain, &lossy(prompt));
                    b.close();
                }
                b.open(Role::Button);
                b.name(&words.say(Word::Accept, &[]));
                b.style(look::GOAL_BTN);
                if pending {
                    b.state(State::Disabled);
                }
                b.bind(bindings.insert(Act::AcceptOffer { offer: number }));
                b.close();
                b.close();
            }
            b.close();
            b.close();
        }
    }
    if let Some(accept) = last {
        if let Some(line) = copy_offers::accepted(accept, words) {
            b.open(Role::Status);
            b.name(&line);
            b.text(Run::Plain, &line);
            b.close();
        } else if let Some(line) = copy_offers::refusal(root, accept, chat.copy(), words) {
            b.open(Role::Alert);
            b.style(look::REFUSAL);
            b.name(&line);
            b.text(Run::Plain, &line);
            b.close();
        }
    }
}
