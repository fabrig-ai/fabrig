//! A reach's subject in shared words (temper/docs/design/client/pages/needs-you.md, 1;
//! temper/docs/design/client/pages/home-decisions.md, 1).
use crate::words::{Word, Words};
use alloc::boxed::Box;
use jig_client::contract::Budgets;
use skein_lib::bytes;
use skein_ui::phrases::Hole;
use temper_client_domain::{
    Domain,
    pages::{
        findings::{self, Card},
        needs::{self, Judgement, Need, Path},
    },
};
use temper_client_protocol_wire::v1::{NeedNode, NeedNodeKind};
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
    allowed_words(w, reach, budgets, Word::AllowedDecide, Word::AllowedHandsOff)
}

/// The same reason as a fact value, without its label.
#[must_use]
pub fn allowed_value(w: &Words, reach: &Reach, budgets: Budgets) -> Option<Box<[u8]>> {
    allowed_words(w, reach, budgets, Word::AllowedValueDecide, Word::AllowedValueHandsOff)
}

fn allowed_words(w: &Words, reach: &Reach, budgets: Budgets, decide: Word, moved: Word) -> Option<Box<[u8]>> {
    let word = match reach.class {
        Class::Ask if reach.moved() => moved,
        Class::Decide | Class::Ask => decide,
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

/// A question's path, said the same way in every shell (temper/docs/design/client/pages/needs-you.md, 1).
#[must_use]
pub fn path(root: &Domain, w: &Words, need: Need<'_>) -> Option<Box<[u8]>> {
    Some(path_words(w, &needs::path(root, need)?))
}

fn path_words(w: &Words, path: &Path<'_>) -> Box<[u8]> {
    let mut line = Box::<[u8]>::default();
    let step = w.say(Word::NeedPathStep, &[]);
    for node in &path.nodes {
        let text = node_words(w, node);
        line = if line.is_empty() { text } else { bytes::concat(&[&line, &step, &text]) };
    }
    match &path.judgement {
        Judgement::Unknown => line,
        Judgement::Unjudged => bytes::concat(&[&line, &w.say(Word::NeedPathUnjudged, &[])]),
        Judgement::Asked { reach, suggestion } => {
            let subject = match &reach.reason {
                Reason::Kind => bytes::copy_of(reach.kind.name()),
                Reason::Set { name: Some(name), .. } => bytes::copy_of(name.as_bytes()),
                Reason::Set { name: None, .. } => w.say(Word::NeedPathSet, &[]),
                Reason::Always => w.say(Word::NeedPathAlways, &[]),
            };
            let asks = w.say(Word::NeedPathAsks, &[Hole::Name(subject)]);
            let suggests = match suggestion {
                Some(took) => w.say(Word::NeedPathSuggests, &[Hole::Name(bytes::copy_of(took))]),
                None => Box::default(),
            };
            bytes::concat(&[&line, &asks, &suggests])
        }
    }
}

fn node_words(w: &Words, node: &NeedNode) -> Box<[u8]> {
    let word = match node.kind {
        NeedNodeKind::Build => return w.say(Word::NeedPathBuild, &[]),
        NeedNodeKind::Repair => return w.say(Word::NeedPathRepair, &[]),
        NeedNodeKind::Resolution => return w.say(Word::NeedPathResolution, &[]),
        NeedNodeKind::Change => Word::NeedPathChange,
        NeedNodeKind::Goal => Word::NeedPathGoal,
        NeedNodeKind::Milestone => Word::NeedPathMilestone,
        NeedNodeKind::Chat => Word::NeedPathChat,
        NeedNodeKind::Task => Word::NeedPathTask,
    };
    w.say(word, &[Hole::Number(node.task)])
}

/// A need's reason line, every shell's (temper/docs/design/client/pages/README.md, Needs you, Why it reached you).
#[must_use]
pub fn why(root: &Domain, w: &Words, need: Need<'_>) -> Option<Box<[u8]>> {
    why_words(root, w, &needs::why(root, need)?, false)
}
/// The same reason, said of one card or several (client/pages/needs-you.md, 1, In the plural).
#[must_use]
pub fn why_words(root: &Domain, w: &Words, why: &needs::Why, plural: bool) -> Option<Box<[u8]>> {
    why_as(root, w, why, if plural { ReasonForm::Plural } else { ReasonForm::Line })
}

/// The same reason in a labelled fact, without the sentence's prefix.
#[must_use]
pub fn why_fact(root: &Domain, w: &Words, why: &needs::Why) -> Option<Box<[u8]>> {
    why_as(root, w, why, ReasonForm::Fact)
}

/// A finding's singular reason needs the card's pull or party; its grouping key does not.
#[must_use]
pub fn why_finding(root: &Domain, w: &Words, card: &Card, fact: bool) -> Option<Box<[u8]>> {
    if let Some(ask) = card.acceptance() {
        if ask.raised
            && let Some(party) = ask.asked
        {
            let word = if fact { Word::WhyFactFindingAcceptRaised } else { Word::WhyFindingAcceptRaised };
            return Some(w.say(word, &[Hole::Number(party)]));
        }
        if let Some(pull) = card.acceptance_pull() {
            let word = if fact { Word::WhyFactFindingAccept } else { Word::WhyFindingAccept };
            return Some(w.say(word, &[Hole::Number(pull)]));
        }
        let word = if fact { Word::WhyFactFindingAcceptLanded } else { Word::WhyFindingAcceptLanded };
        return Some(w.say(word, &[]));
    }
    let why = findings::why(root, findings::Need::Finding(card))?;
    why_as(root, w, &why, if fact { ReasonForm::Fact } else { ReasonForm::Line })
}

#[derive(Clone, Copy)]
enum ReasonForm {
    Line,
    Plural,
    Fact,
}
impl ReasonForm {
    const fn word(self, line: Word, plural: Word, fact: Word) -> Word {
        match self {
            Self::Line => line,
            Self::Plural => plural,
            Self::Fact => fact,
        }
    }
}

fn why_as(root: &Domain, w: &Words, why: &needs::Why, form: ReasonForm) -> Option<Box<[u8]>> {
    use needs::{Holds, Why};
    let word = match why {
        Why::Direct => form.word(Word::WhyDirect, Word::WhyPluralDirect, Word::WhyFactDirect),
        Why::Proposal => form.word(Word::WhyProposal, Word::WhyPluralProposal, Word::WhyFactProposal),
        Why::Held => form.word(Word::WhyHeld, Word::WhyPluralHeld, Word::WhyFactHeld),
        Why::Funds => {
            if super::budgets(root) == Budgets::Off {
                return None;
            }
            form.word(Word::WhyFunds, Word::WhyPluralFunds, Word::WhyFactFunds)
        }
        Why::Finding { project, holds } => {
            let (word, hole) = match holds {
                Holds::Area { name } => (
                    form.word(Word::WhyFindingArea, Word::WhyPluralFindingArea, Word::WhyFactArea),
                    Hole::Name(name.clone()),
                ),
                Holds::Triager | Holds::Owner => {
                    let word = if *holds == Holds::Triager {
                        form.word(Word::WhyFindingTriager, Word::WhyPluralFindingTriager, Word::WhyFactTriager)
                    } else {
                        form.word(Word::WhyFindingOwner, Word::WhyPluralFindingOwner, Word::WhyFactOwner)
                    };
                    let name = crate::common::project_name(root.pages().me(root.client()), *project)
                        .unwrap_or(w.say(Word::Project, &[Hole::Number(u64::from(*project))]));
                    (word, Hole::Name(name))
                }
                Holds::Raised { task, blocked: false } => (
                    form.word(
                        Word::WhyFindingRaisedDelivered,
                        Word::WhyPluralFindingRaisedDelivered,
                        Word::WhyFactRaisedDelivered,
                    ),
                    Hole::Number(*task),
                ),
                Holds::Raised { task, blocked: true } => (
                    form.word(
                        Word::WhyFindingRaisedBlocked,
                        Word::WhyPluralFindingRaisedBlocked,
                        Word::WhyFactRaisedBlocked,
                    ),
                    Hole::Number(*task),
                ),
                Holds::Accept { raised } => {
                    return match form {
                        ReasonForm::Plural => Some(w.say(
                            if *raised { Word::WhyPluralFindingAcceptRaised } else { Word::WhyPluralFindingAccept },
                            &[],
                        )),
                        ReasonForm::Line | ReasonForm::Fact => None,
                    };
                }
            };
            return Some(w.say(word, &[hole]));
        }
        Why::Reach { project, reach } => return why_reach(root, w, *project, reach, form),
    };
    Some(w.say(word, &[]))
}
fn why_reach(root: &Domain, w: &Words, project: u32, reach: &Reach, form: ReasonForm) -> Option<Box<[u8]>> {
    let plural = match form {
        ReasonForm::Plural => true,
        ReasonForm::Line | ReasonForm::Fact => false,
    };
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
        Reason::Always => {
            return Some(w.say(form.word(Word::WhyAlways, Word::WhyPluralAlways, Word::WhyFactAlways), &[]));
        }
    };
    let class = match reach.class {
        Class::Ask if !reach.moved() => Word::WhyAsk,
        Class::MustAsk => Word::WhyMustAsk,
        Class::Wait => Word::WhyWait,
        Class::Decide if reach.moved() => Word::WhyHandsOn,
        Class::Ask | Class::Decide => return None,
    };
    Some(w.say(
        form.word(Word::WhyReach, Word::WhyPluralReach, Word::WhyFactReach),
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
fn path_set(root: &Domain, w: &Words, project: u32) -> Box<[u8]> {
    let name = crate::common::project_name(root.pages().me(root.client()), project)
        .unwrap_or(w.say(Word::Project, &[Hole::Number(u64::from(project))]));
    w.say(Word::WhyPathSet, &[Hole::Name(name)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::Shell;
    use skein_lib::{List, Name};
    use temper_protocol_reaches::Dial;

    #[test]
    fn question_paths_say_the_chat_judgement_with_its_subject() {
        const CHAT: u64 = 1;
        const CHANGE: u64 = 2;
        const BUILD: u64 = 3;
        let words = Words::english(temper_client_protocol_wire::FORGE, 256, Shell::Browser).expect("English");
        let nodes = temper_fixtures::client_documents::dependency_path(BUILD, CHANGE, CHAT);
        let reach = Reach {
            kind: Kind::Dependency,
            class: Class::Ask,
            reason: Reason::Kind,
            under: 0,
            sets: 0,
            matched: 0,
            dial: Dial::AsSet,
            words: None,
        };
        for (judgement, expected) in [
            (Judgement::Unknown, "build → change 2 → your chat 1"),
            (Judgement::Unjudged, "build → change 2 → your chat 1: didn't judge it"),
            (
                Judgement::Asked { reach, suggestion: Some(b"crc32fast") },
                "build → change 2 → your chat 1: asks you (dependency); suggests crc32fast",
            ),
            (
                Judgement::Asked {
                    reach: Reach { reason: Reason::Set { number: 1, name: Name::from_checked(b"schemas") }, ..reach },
                    suggestion: None,
                },
                "build → change 2 → your chat 1: asks you (schemas)",
            ),
            (
                Judgement::Asked {
                    reach: Reach { reason: Reason::Set { number: 1, name: None }, ..reach },
                    suggestion: None,
                },
                "build → change 2 → your chat 1: asks you (a path set)",
            ),
            (
                Judgement::Asked { reach: Reach { reason: Reason::Always, ..reach }, suggestion: None },
                "build → change 2 → your chat 1: asks you (always)",
            ),
        ] {
            let path = Path { nodes: List::from_boxed(nodes.as_slice().into()), judgement };
            assert_eq!(path_words(&words, &path).as_ref(), expected.as_bytes());
        }
    }
}
