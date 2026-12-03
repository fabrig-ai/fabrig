//! The copy's offers and their answers (temper/docs/design/client/tui/pages/copy.md, 4–7).
use super::foot::{self, OptionItem, Options};
use crate::{
    Event, Told, Tui, look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use skein_lib::{Decimal, List, bytes::concat};
use skein_ui::phrases::Hole;
use temper_client_domain::{
    Address, Domain,
    forge::words::lossy,
    pages::{
        Act,
        chat::{Accept, Accepted, Chat, Copy},
    },
};
use temper_client_protocol_wire::v1 as w;
use temper_client_view_parts::{common::home::number_word, copy_offers};

fn chat_on(root: &Domain) -> Option<&Chat> {
    let Address::Chat { .. } = root.pages().address() else { return None };
    root.pages().chat()
}

fn newest(copy: &w::CopyAnswer) -> Option<u32> {
    let mut newest = None;
    for offer in copy.offer.iter().chain(copy.offers.iter()) {
        newest = Some(newest.unwrap_or(0).max(offer.number));
    }
    newest
}

fn latest_refusal<'a>(chat: &'a Chat, tui: &Tui) -> Option<&'a Accept> {
    let accepts = chat.accepts();
    if tui.offer_refusal_hidden(chat.task, accepts.len()) {
        return None;
    }
    let last = accepts.last()?;
    match &last.answer {
        Accepted::Refused(_) | Accepted::CoreRefused(_) | Accepted::Lost => Some(last),
        Accepted::Asked | Accepted::Landing { .. } | Accepted::Started { .. } => None,
    }
}

fn aside_still(chat: &Chat, copy: &w::CopyAnswer, tui: &Tui, latest: u32) -> bool {
    let Some(through) = tui.offers_aside(chat.task) else { return false };
    if let Some(Accept { answer: Accepted::Refused(reason), .. }) = latest_refusal(chat, tui)
        && copy_offers::reoffered(copy, reason)
    {
        return false;
    }
    latest <= through
}

/// Release an aside when a new or reoffered choice stands, even behind typed words.
pub fn sync_offers(tui: &mut Tui, root: &Domain) {
    let Some(chat) = chat_on(root) else { return };
    if tui.offers_aside(chat.task).is_some()
        && let Copy::Held(copy) = chat.copy()
        && let Some(latest) = newest(copy)
        && !aside_still(chat, copy, tui, latest)
    {
        tui.step(Told::ShowOffers { chat: chat.task });
    }
    if !super::conversation_drawn(root, tui) && latest_refusal(chat, tui).is_some() {
        // This screen has no refusal line to redraw.
        let _changed = tui.hide_offer_refusal(chat.task, chat.accepts().len());
    }
}

fn head(count: u32, words: &Words) -> Box<[u8]> {
    if count == 1 {
        return words.say(Word::OfferOne, &[]);
    }
    let count = if count == 10 {
        words.say(Word::OfferTen, &[])
    } else if let Some(word) = number_word(count) {
        words.view().say(word, &[])
    } else {
        Decimal::of(u64::from(count)).as_bytes().into()
    };
    words.say(Word::OfferMany, &[Hole::Name(count)])
}

pub(super) fn list(root: &Domain, tui: &Tui, words: &Words) -> Option<Options> {
    let chat = chat_on(root)?;
    let Copy::Held(copy) = chat.copy() else { return None };
    let through = newest(copy)?;
    if aside_still(chat, copy, tui, through) {
        return None;
    }
    let standing = copy_offers::standing(copy);
    let head = head(standing.len(), words);
    let mut items = List::with_capacity(standing.len().saturating_add(1));
    let escape = Event::OffersAside {
        chat: chat.task,
        through,
        refusal: if latest_refusal(chat, tui).is_some() { Some(chat.accepts().len()) } else { None },
    };
    for (&number, offer) in standing.iter().rev() {
        let exit = copy_offers::exit_for(copy, offer);
        let side = match exit {
            Some(exit) => &exit.kind,
            None => {
                if offer.way.is_none() {
                    &w::ExitKind::Landing
                } else {
                    &w::ExitKind::Delegate
                }
            }
        };
        let choice = copy_offers::label(offer, exit, words.view());
        items
            .push(OptionItem {
                name: foot::lists::numbered(&choice, u64::from(items.len()).saturating_add(1), words),
                words: match &offer.prompt {
                    Some(prompt) => lossy(prompt),
                    None => Box::default(),
                },
                side: words.say(
                    match side {
                        w::ExitKind::Landing => Word::OfferOpens,
                        w::ExitKind::Delegate => Word::OfferStarts,
                    },
                    &[],
                ),
                selected: items.is_empty(),
                disabled: false,
                event: Event::Act { act: Act::AcceptOffer { offer: number } },
            })
            .expect("one choice per offer");
    }
    items
        .push(OptionItem {
            name: foot::lists::numbered(&words.say(Word::Else, &[]), u64::from(items.len()).saturating_add(1), words),
            words: Box::default(),
            side: Box::default(),
            selected: false,
            disabled: false,
            event: escape.clone(),
        })
        .expect("else fits after the offers");
    Some(Options {
        style: look::OFFER,
        why: None,
        name: head.clone(),
        head: Some(head),
        close_work: Box::default(),
        items: items.into_boxed(),
        escape,
    })
}

pub(super) fn hint(root: &Domain, tui: &Tui, words: &Words) -> Option<(u64, Box<[u8]>)> {
    let chat = chat_on(root)?;
    let Copy::Held(copy) = chat.copy() else { return None };
    if !aside_still(chat, copy, tui, newest(copy)?) {
        return None;
    }
    let count = copy.offers.len().saturating_add(u32::from(copy.offer.is_some()));
    let line = if count == 1 {
        words.say(Word::OfferAsideOne, &[])
    } else {
        words.say(Word::OfferAsideMany, &[Hole::Number(u64::from(count))])
    };
    Some((chat.task, line))
}

pub(super) fn accepted(accept: &Accept, words: &Words) -> Option<Box<[u8]>> {
    let line = copy_offers::accepted(accept, words.view())?;
    Some(concat(&[b"\xe2\x97\x8f ", &line]))
}

pub(super) fn refusal(root: &Domain, tui: &Tui, words: &Words) -> Option<Box<[u8]>> {
    let chat = chat_on(root)?;
    let accept = latest_refusal(chat, tui)?;
    copy_offers::refusal(root, accept, chat.copy(), words.view())
}
