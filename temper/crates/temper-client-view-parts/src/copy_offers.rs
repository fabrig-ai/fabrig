//! Offer order, exit names and answers shared by the web and TUI (temper/docs/design/client/tui/pages/copy.md, 4–6).
use crate::{
    common, shared,
    words::{Word, Words},
};
use alloc::boxed::Box;
use skein_lib::{Map, bytes::concat};
use skein_ui::phrases::Hole;
use temper_client_domain::{
    Domain,
    forge::words::lossy,
    pages::chat::{Accept, Accepted, Copy},
};
use temper_client_protocol_wire::v1 as w;

/// The two sources of offers share one number space.
#[must_use]
pub fn standing(copy: &w::CopyAnswer) -> Map<u32, &w::StandingOffer> {
    let mut standing = Map::with_capacity(copy.offers.len().saturating_add(1));
    for offer in copy.offer.iter().chain(copy.offers.iter()) {
        let _prior = standing.insert(offer.number, offer).expect("both parts of the copy fit");
    }
    standing
}

/// Every offer uses its exit's recorded headline, or the way's name if the exit is gone.
#[must_use]
pub fn label(offer: &w::StandingOffer, exit: Option<&w::ChatExit>, words: &Words) -> Box<[u8]> {
    concat(&[&headline(offer, exit, words), &words.say(Word::OfferSeparator, &[]), &lossy(&offer.title)])
}

#[must_use]
pub fn reoffered(copy: &w::CopyAnswer, reason: &w::LandRefusal) -> bool {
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

#[must_use]
pub fn exit_for<'a>(copy: &'a w::CopyAnswer, offer: &w::StandingOffer) -> Option<&'a w::ChatExit> {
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

#[must_use]
pub fn accepted(accept: &Accept, words: &Words) -> Option<Box<[u8]>> {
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

#[must_use]
pub fn refusal(root: &Domain, accept: &Accept, copy: Copy<'_>, words: &Words) -> Option<Box<[u8]>> {
    let lost = words.say(Word::OfferLost, &[]);
    let prefix = words.say(Word::OfferNotAccepted, &[]);
    match &accept.answer {
        Accepted::Refused(reason) => {
            let line = refused(root, accept, reason, words);
            if let Copy::Held(copy) = copy
                && reoffered(copy, reason)
            {
                Some(concat(&[&prefix, &line, &words.say(Word::OfferAgain, &[])]))
            } else {
                Some(concat(&[&prefix, &line]))
            }
        }
        Accepted::CoreRefused(bytes) => {
            if let Some(reason) = shared::core_refusal_words(bytes, root.client().domain_limits(), words) {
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
                    Hole::Name(project_name(root).unwrap_or_default()),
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

fn project_name(root: &Domain) -> Option<Box<[u8]>> {
    let me = root.pages().me(root.client())?;
    let project = root.pages().project().unwrap_or(me.projects.get(0)?.project);
    common::project_name(Some(me), project)
}
