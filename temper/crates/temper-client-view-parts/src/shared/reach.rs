//! A reach's subject in shared words (temper/docs/design/client/pages/needs-you.md, 1;
//! temper/docs/design/client/pages/home-decisions.md, 1).
use crate::words::{Word, Words};
use alloc::boxed::Box;
use jig_client::contract::Budgets;
use skein_ui::phrases::Hole;
use temper_protocol_reaches::{Class, Classes, Kind, Reach, Reason, Subject};

/// A subject's plural in a table drawn on How work runs or a proposal card.
#[must_use]
pub fn object(w: &Words, subject: Subject, under: u8, classes: &Classes, budgets: Budgets) -> Option<Box<[u8]>> {
    if subject == Subject::Kind(Kind::Money) && budgets == Budgets::Off {
        return None;
    }
    let words = match subject {
        Subject::Kind(kind) => w.say(kind_object(kind), &[]),
        Subject::Set(number) => match classes.set(number) {
            Some(set) => set_object(w, Some(&set.name)),
            None => set_object(w, None),
        },
    };
    Some(under_words(w, words, under_item_words(under, classes)))
}
fn kind_object(kind: Kind) -> Word {
    match kind {
        Kind::Wording => Word::ReachWording,
        Kind::Retry => Word::ReachRetry,
        Kind::Implementation => Word::ReachImplementation,
        Kind::Tests => Word::ReachTests,
        Kind::Dependency => Word::ReachDependency,
        Kind::Departure => Word::ReachDeparture,
        Kind::Money => Word::ReachMoney,
        Kind::Irreversible => Word::ReachIrreversible,
        Kind::Rules => Word::ReachRules,
        Kind::Other => Word::ReachOther,
        Kind::Findings => Word::ReachFindings,
    }
}
fn set_object(w: &Words, name: Option<&[u8]>) -> Box<[u8]> {
    match name {
        Some(name) => w.say(Word::ReachSet, &[Hole::Name(name.into())]),
        None => w.say(Word::ReachPathSet, &[]),
    }
}
fn under_words(w: &Words, object: Box<[u8]>, words: Option<&[u8]>) -> Box<[u8]> {
    if let Some(words) = words {
        return w.say(Word::ReachUnder, &[Hole::Name(object), Hole::Name(words.into())]);
    }
    object
}
fn under_item_words(under: u8, classes: &Classes) -> Option<&[u8]> {
    let item = classes.items.get(usize::from(under.checked_sub(1)?))?;
    if item.words.is_empty() { None } else { Some(&item.words) }
}
fn reach_words(reach: &Reach) -> Option<&[u8]> {
    Some(reach.words.as_ref()?.as_bytes())
}

/// What allowed a decided reach, if its reason is visible.
#[must_use]
pub fn allowed(w: &Words, reach: &Reach, budgets: Budgets) -> Option<Box<[u8]>> {
    let word = match reach.class {
        Class::Ask if reach.moved() => Word::AllowedHandsOff,
        Class::Decide | Class::Ask => Word::AllowedDecide,
        Class::MustAsk | Class::Wait => return None,
    };
    let words = reach_words(reach);
    let object = match reach.reason {
        Reason::Kind if reach.kind == Kind::Money && budgets == Budgets::Off => return None,
        Reason::Kind => {
            if reach.kind == Kind::Findings
                && let Some(words) = words
            {
                return Some(w.say(word, &[Hole::Name(words.into())]));
            }
            w.say(kind_object(reach.kind), &[])
        }
        Reason::Set { name, .. } => match name {
            Some(name) => set_object(w, Some(name.as_bytes())),
            None => set_object(w, None),
        },
        Reason::Always => return None,
    };
    Some(w.say(word, &[Hole::Name(under_words(w, object, words))]))
}

/// A need's reason line, every shell's (temper/docs/design/client/pages/README.md, Needs you, Why it reached you).
#[must_use]
pub fn why(
    root: &temper_client_domain::Domain,
    w: &Words,
    need: temper_client_domain::pages::needs::Need<'_>,
) -> Option<Box<[u8]>> {
    why_words(root, w, &temper_client_domain::pages::needs::why(root, need)?, false)
}
/// The same reason, said of one card or several (client/pages/needs-you.md, 1, In the plural).
#[must_use]
pub fn why_words(
    root: &temper_client_domain::Domain,
    w: &Words,
    why: &temper_client_domain::pages::needs::Why,
    plural: bool,
) -> Option<Box<[u8]>> {
    use temper_client_domain::pages::needs::{Holds, Why};
    let word = match why {
        Why::Direct => {
            if plural {
                Word::WhyPluralDirect
            } else {
                Word::WhyDirect
            }
        }
        Why::Proposal => {
            if plural {
                Word::WhyPluralProposal
            } else {
                Word::WhyProposal
            }
        }
        Why::Held => {
            if plural {
                Word::WhyPluralHeld
            } else {
                Word::WhyHeld
            }
        }
        Why::Funds => {
            if super::budgets(root) == Budgets::Off {
                return None;
            }
            if plural { Word::WhyPluralFunds } else { Word::WhyFunds }
        }
        Why::Finding { project, holds } => {
            let (one, many, hole) = match holds {
                Holds::Area { name } => (Word::WhyFindingArea, Word::WhyPluralFindingArea, Hole::Name(name.clone())),
                Holds::Triager | Holds::Owner => {
                    let (one, many) = if *holds == Holds::Triager {
                        (Word::WhyFindingTriager, Word::WhyPluralFindingTriager)
                    } else {
                        (Word::WhyFindingOwner, Word::WhyPluralFindingOwner)
                    };
                    let name = crate::common::project_name(root.pages().me(root.client()), *project)
                        .unwrap_or(w.say(Word::Project, &[Hole::Number(u64::from(*project))]));
                    (one, many, Hole::Name(name))
                }
                Holds::Raised { task, blocked: false } => {
                    (Word::WhyFindingRaisedDelivered, Word::WhyPluralFindingRaisedDelivered, Hole::Number(*task))
                }
                Holds::Raised { task, blocked: true } => {
                    (Word::WhyFindingRaisedBlocked, Word::WhyPluralFindingRaisedBlocked, Hole::Number(*task))
                }
            };
            return Some(w.say(if plural { many } else { one }, &[hole]));
        }
        Why::Reach { project, reach } => return why_reach(root, w, *project, reach, plural),
    };
    Some(w.say(word, &[]))
}
fn why_reach(
    root: &temper_client_domain::Domain,
    w: &Words,
    project: u32,
    reach: &Reach,
    plural: bool,
) -> Option<Box<[u8]>> {
    let clause = match reach.reason {
        Reason::Kind if reach.kind == Kind::Money && super::budgets(root) == Budgets::Off => return None,
        Reason::Kind => w.say(why_kind(reach.kind, plural), &[]),
        Reason::Set { name, .. } => {
            let name = match name {
                Some(name) => name.as_bytes().into(),
                None => path_set(root, w, project),
            };
            w.say(if plural { Word::WhyPluralSet } else { Word::WhySet }, &[Hole::Name(name)])
        }
        Reason::Always => return Some(w.say(if plural { Word::WhyPluralAlways } else { Word::WhyAlways }, &[])),
    };
    let class = match reach.class {
        Class::Ask if !reach.moved() => Word::WhyAsk,
        Class::MustAsk => Word::WhyMustAsk,
        Class::Wait => Word::WhyWait,
        Class::Decide if reach.moved() => Word::WhyHandsOn,
        Class::Ask | Class::Decide => return None,
    };
    Some(w.say(
        if plural { Word::WhyPluralReach } else { Word::WhyReach },
        &[Hole::Name(under_words(w, clause, reach_words(reach))), Hole::Name(w.say(class, &[]))],
    ))
}
fn why_kind(kind: Kind, plural: bool) -> Word {
    let (one, many) = match kind {
        Kind::Wording => (Word::WhyWording, Word::WhyPluralWording),
        Kind::Retry => (Word::WhyRetry, Word::WhyPluralRetry),
        Kind::Implementation => (Word::WhyImplementation, Word::WhyPluralImplementation),
        Kind::Tests => (Word::WhyTests, Word::WhyPluralTests),
        Kind::Dependency => (Word::WhyDependency, Word::WhyPluralDependency),
        Kind::Departure => (Word::WhyDeparture, Word::WhyPluralDeparture),
        Kind::Money => (Word::WhyMoney, Word::WhyPluralMoney),
        Kind::Irreversible => (Word::WhyIrreversible, Word::WhyPluralIrreversible),
        Kind::Rules => (Word::WhyRules, Word::WhyPluralRules),
        Kind::Other => (Word::WhyOther, Word::WhyPluralOther),
        Kind::Findings => (Word::WhyFindings, Word::WhyPluralFindings),
    };
    if plural { many } else { one }
}
fn path_set(root: &temper_client_domain::Domain, w: &Words, project: u32) -> Box<[u8]> {
    let name = crate::common::project_name(root.pages().me(root.client()), project)
        .unwrap_or(w.say(Word::Project, &[Hole::Number(u64::from(project))]));
    w.say(Word::WhyPathSet, &[Hole::Name(name)])
}
