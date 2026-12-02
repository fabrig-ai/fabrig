//! The copy's offers and their answers (temper/docs/design/client/tui/pages/copy.md, 4–7).
use super::foot::{self, OptionItem, Options};
use crate::{
    Event, Told, Tui, look,
    words::{Word, Words},
};
use alloc::boxed::Box;
use skein_lib::{Decimal, List, Map, bytes::concat};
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
use temper_client_view_parts::{common::home::number_word, shared};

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

fn reoffered(copy: &w::CopyAnswer, reason: &w::LandRefusal) -> bool {
    let again = match reason {
        w::LandRefusal::WayNotExit(answer) => answer.again,
        w::LandRefusal::RecipeChanged(answer) => answer.again,
        w::LandRefusal::NoCopy
        | w::LandRefusal::Ended
        | w::LandRefusal::NotRequester(_)
        | w::LandRefusal::NoOffer
        | w::LandRefusal::Superseded(_)
        | w::LandRefusal::Retired
        | w::LandRefusal::Landed
        | w::LandRefusal::Busy(_)
        | w::LandRefusal::HeadMoved(_)
        | w::LandRefusal::DelegateNotAccepted
        | w::LandRefusal::Started(_)
        | w::LandRefusal::Words(_) => None,
    };
    for offer in copy.offer.iter().chain(copy.offers.iter()) {
        if again == Some(offer.number) {
            return true;
        }
    }
    false
}

fn aside_still(chat: &Chat, copy: &w::CopyAnswer, tui: &Tui, latest: u32) -> bool {
    let Some(through) = tui.offers_aside(chat.task) else { return false };
    if let Some(Accept { answer: Accepted::Refused(reason), .. }) = latest_refusal(chat, tui)
        && reoffered(copy, reason)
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

fn exit_for<'a>(copy: &'a w::CopyAnswer, offer: &w::StandingOffer) -> Option<&'a w::ChatExit> {
    for exit in &copy.exits {
        let fits = match &offer.way {
            Some(way) => way == &exit.name,
            None => exit.kind == w::ExitKind::Landing,
        };
        if fits {
            return Some(exit);
        }
    }
    None
}

fn headline(offer: &w::StandingOffer, exit: Option<&w::ChatExit>, words: &Words) -> Box<[u8]> {
    if let Some(exit) = exit {
        lossy(&exit.headline)
    } else if let Some(way) = &offer.way {
        lossy(way)
    } else {
        words.say(Word::OfferLand, &[])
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
    let mut standing = Map::with_capacity(copy.offers.len().saturating_add(1));
    for offer in copy.offer.iter().chain(copy.offers.iter()) {
        let _prior = standing.insert(offer.number, offer).expect("both parts of the copy fit");
    }
    let head = head(standing.len(), words);
    let mut items = List::with_capacity(standing.len().saturating_add(1));
    let escape = Event::OffersAside {
        chat: chat.task,
        through,
        refusal: if latest_refusal(chat, tui).is_some() { Some(chat.accepts().len()) } else { None },
    };
    let separator = words.say(Word::Separator, &[]);
    for (&number, offer) in standing.iter().rev() {
        let exit = exit_for(copy, offer);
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
        let choice = concat(&[&headline(offer, exit, words), &separator, &lossy(&offer.title)]);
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

fn waits(prompt: &[u8]) -> Option<&[u8]> {
    let mut start = 0;
    for (at, byte) in prompt.iter().enumerate() {
        if *byte != b'.' && *byte != b'?' && *byte != b'!' {
            continue;
        }
        let next = at.saturating_add(1);
        if let Some(after) = prompt.get(next)
            && !after.is_ascii_whitespace()
        {
            continue;
        }
        let sentence = prompt.get(start..at)?.trim_ascii();
        if let Some(tail) = sentence.strip_prefix(b"It ") {
            return Some(tail);
        }
        start = next;
    }
    prompt.get(start..)?.trim_ascii().strip_prefix(b"It ")
}

pub(super) fn accepted(accept: &Accept, words: &Words) -> Option<Box<[u8]>> {
    match &accept.answer {
        Accepted::Landing { task } => {
            let line = words.say(Word::OfferLanded, &[Hole::Number(*task), Hole::Name(lossy(&accept.offer.title))]);
            let tail = if let Some(prompt) = &accept.offer.prompt
                && let Some(waits) = waits(prompt)
            {
                words.say(Word::OfferWaits, &[Hole::Name(lossy(waits))])
            } else {
                words.say(Word::OfferFullStop, &[])
            };
            Some(concat(&[&line, &tail]))
        }
        Accepted::Started { task, after, .. } => {
            let line = words.say(
                Word::OfferStarted,
                &[Hole::Name(headline(&accept.offer, accept.exit.as_ref(), words)), Hole::Number(*task)],
            );
            let work = words.say(Word::OfferThisWork, &[Hole::Name(lossy(&accept.offer.title))]);
            let tail = match *after {
                Some(after) => words.say(Word::OfferAfter, &[Hole::Number(after)]),
                None => words.say(Word::OfferFullStop, &[]),
            };
            Some(concat(&[&line, &work, &tail]))
        }
        Accepted::Asked | Accepted::Refused(_) | Accepted::CoreRefused(_) | Accepted::Lost => None,
    }
}

pub(super) fn refusal(root: &Domain, tui: &Tui, words: &Words) -> Option<Box<[u8]>> {
    let chat = chat_on(root)?;
    let accept = latest_refusal(chat, tui)?;
    let lost = words.say(Word::OfferLost, &[]);
    let prefix = words.say(Word::OfferNotAccepted, &[]);
    match &accept.answer {
        Accepted::Refused(reason) => {
            let line = refused(root, accept, reason, words);
            if let Copy::Held(copy) = chat.copy()
                && reoffered(copy, reason)
            {
                Some(concat(&[&prefix, &line, &words.say(Word::OfferAgain, &[])]))
            } else {
                Some(concat(&[&prefix, &line]))
            }
        }
        Accepted::CoreRefused(bytes) => {
            if let Some(reason) = shared::core_refusal_words(bytes, root.client().domain_limits(), words.view()) {
                Some(reason)
            } else {
                Some(concat(&[&prefix, &lost]))
            }
        }
        Accepted::Lost => Some(concat(&[&prefix, &lost])),
        Accepted::Asked | Accepted::Landing { .. } | Accepted::Started { .. } => None,
    }
}

fn refused(root: &Domain, accept: &Accept, reason: &w::LandRefusal, words: &Words) -> Box<[u8]> {
    let word = match reason {
        w::LandRefusal::NoCopy => Word::OfferNoCopy,
        w::LandRefusal::Ended => Word::OfferEnded,
        w::LandRefusal::NotRequester(_) => Word::OfferNotRequester,
        w::LandRefusal::NoOffer => Word::OfferNoOffer,
        w::LandRefusal::Superseded(_) => Word::OfferSuperseded,
        w::LandRefusal::Retired => Word::OfferRetired,
        w::LandRefusal::Landed => Word::OfferAlreadyLanded,
        w::LandRefusal::Busy(answer) => return words.say(Word::OfferBusy, &[Hole::Number(answer.change)]),
        w::LandRefusal::HeadMoved(answer) => return words.say(Word::OfferHeadMoved, &[Hole::Number(answer.change)]),
        w::LandRefusal::WayNotExit(_) | w::LandRefusal::RecipeChanged(_) => {
            let word = if let w::LandRefusal::WayNotExit(_) = reason {
                Word::OfferWayNotExit
            } else {
                Word::OfferRecipeChanged
            };
            return words.say(
                word,
                &[
                    Hole::Name(foot::project_name(root, root.pages().project()).unwrap_or_default()),
                    Hole::Name(headline(&accept.offer, accept.exit.as_ref(), words)),
                ],
            );
        }
        w::LandRefusal::DelegateNotAccepted => {
            return words.say(
                Word::OfferDelegateNotAccepted,
                &[Hole::Name(headline(&accept.offer, accept.exit.as_ref(), words))],
            );
        }
        w::LandRefusal::Started(answer) => return words.say(Word::OfferAlreadyStarted, &[Hole::Number(answer.task)]),
        w::LandRefusal::Words(answer) => return lossy(&answer.words),
    };
    words.say(word, &[])
}
