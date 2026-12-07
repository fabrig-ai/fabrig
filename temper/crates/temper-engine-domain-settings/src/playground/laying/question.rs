//! The asker's credit, the chat's holding and its card (temper/docs/design/domain/copies/following.md, 5).
use super::{Laying, Numbers, piece as named_piece, tasks};
use alloc::boxed::Box;
use jig_domain_contract::ops::AskedAbove;
use jig_domain_core_vocabulary::tasks as t;
use skein_lib::{Decimal, List, bytes::concat};
use temper_engine_domain_forge::{
    self as forge,
    playground_story::{PieceState, Requester, Seed, SeedPiece},
};
use temper_protocol_reaches as reach;

pub(super) struct Relay {
    chat: u64,
    passed: Option<t::Passed>,
}

pub(super) fn through(seed: &Seed, numbers: &Numbers, piece: &SeedPiece) -> Option<Relay> {
    match &piece.requester {
        Requester::Person | Requester::Triager => None,
        Requester::Chat(chat) => Some(Relay { chat: numbers.get(chat).task, passed: None }),
        Requester::Piece(parent) => {
            let milestone = named_piece(seed, parent).expect("the asking goal has a milestone");
            match &milestone.requester {
                Requester::Chat(chat) => Some(Relay {
                    chat: numbers.get(chat).task,
                    passed: Some(t::Passed { task: numbers.get(parent).task, requester: false }),
                }),
                Requester::Person | Requester::Triager => None,
                Requester::Piece(_) => unreachable!("a seeded milestone has a chat or person requester"),
            }
        }
    }
}

const REACH: reach::Reach = reach::Reach {
    kind: reach::Kind::Implementation,
    class: reach::Class::MustAsk,
    reason: reach::Reason::Always,
    under: 0,
    sets: 0,
    matched: 0,
    dial: reach::Dial::AsSet,
    words: None,
};

pub(super) fn ask(lay: &mut Laying, row: &mut t::TaskRecord, seed: &Seed, numbers: &Numbers, piece: &SeedPiece) {
    let PieceState::Asking { question, choices, .. } = &piece.state else { unreachable!("asking piece") };
    let entry = numbers.get(&piece.name);
    let number = entry.question.expect("an asking piece has a numbered question");
    let at = row.last_activity;
    let person = numbers.site().person;
    let from = t::Party::Task(row.number);
    let line = tasks::activity(
        lay,
        row,
        at,
        t::Line::Words {
            message: number,
            by: from,
            kind: t::MessageKind::Question,
            words: choice_words(question, choices),
        },
    );
    let (asked, passed) = match through(seed, numbers, piece) {
        Some(relay) => (t::Party::Task(relay.chat), relay.passed),
        None => (t::Party::Person(person), None),
    };
    row.questions = Box::new([t::QuestionCredit { number, answerer: asked, asked, line, offer: None, passed }]);
    row.asked_requester = true;
    if entry.card.is_none() {
        decided(lay, numbers, piece, row.number, question.clone());
    }
}

fn decided(lay: &mut Laying, numbers: &Numbers, piece: &SeedPiece, task: u64, words: Box<[u8]>) {
    let entry = numbers.get(&piece.name);
    let ordinal = entry.decision.expect("an asking piece has a numbered decision");
    let decision = numbers.site().last_decision.checked_add(ordinal).expect("project decision numbers fit");
    lay.forge(forge::Stored::Decided(forge::Decided {
        project: numbers.site().project,
        number: decision,
        party: numbers.site().person,
        task,
        at: lay.before(piece.times.activity),
        question: words,
        options: Box::new([]),
        took: None,
        why: Box::new([]),
        overturned: false,
        reach: REACH,
        answered: Some(forge::DecisionAnswer {
            asker: entry.task,
            question: entry.question.expect("a numbered question"),
            head: None,
        }),
        goal: None,
    }));
}

// The asker's activity and the holder's inbox carry the ordinary `Choice:` lines.
fn choice_words(words: &[u8], choices: &[Box<[u8]>]) -> Box<[u8]> {
    const PREFIX: &[u8] = b"\nChoice: ";
    let mut length = words.len();
    for choice in choices {
        length = length.checked_add(PREFIX.len()).expect("checked choice prefix");
        length = length.checked_add(choice.len()).expect("checked choice text");
    }
    let mut out = skein_lib::Writer::new(length);
    out.put(words).expect("measured words");
    for choice in choices {
        out.put(PREFIX).expect("measured prefix");
        out.put(choice).expect("measured choice");
    }
    out.finish()
}

pub(super) fn inbox(lay: &mut Laying, row: &mut t::TaskRecord, seed: &Seed, numbers: &Numbers) {
    let mut inbox = List::uncapped();
    let mut lines = List::uncapped();
    let mut subscriptions = List::uncapped();
    for &subscription in &row.subscriptions {
        subscriptions.push(subscription).expect("the chat's existing subscriptions");
    }
    let mut delegates = List::uncapped();
    for &task in &row.delegates {
        delegates.push(task).expect("the chat's existing delegates");
    }
    for piece in &seed.pieces {
        let PieceState::Asking { question, choices, card_question, why } = &piece.state else { continue };
        let Some(relay) = through(seed, numbers, piece) else { continue };
        if relay.chat != row.number {
            continue;
        }
        let entry = numbers.get(&piece.name);
        let at = lay.before(piece.times.activity);
        let number = entry.question.expect("asking piece has its question number");
        let word = t::Word {
            forced: false,
            number,
            from: t::Party::Task(entry.task),
            kind: t::MessageKind::Question,
            words: choice_words(question, choices),
            at,
            hits: 1,
            eligible: false,
            each: false,
            passed: relay.passed,
        };
        let line = tasks::activity(
            lay,
            row,
            at,
            t::Line::Words { message: number, by: word.from, kind: word.kind.clone(), words: word.words.clone() },
        );
        let card = entry.card.expect("a question held by the chat has a numbered card and watch");
        let call = forge::DecidedCall {
            question: card_question.clone(),
            options: choices.clone(),
            took: 0,
            why: why.clone(),
            kind: REACH.kind,
            paths: Box::new([]),
            under: 0,
            answers: Some(number),
        };
        let names = t::CardLink { asker: entry.task, question: number };
        let words = forge::decided_card_words(&call, &word.words, call.options.first().expect("recommended choice"));
        tasks::card(lay, row, numbers.site(), card.task, names, words, piece.times.activity);
        lay.forge(forge::Stored::ChatCard(forge::ChatCard {
            chat: row.number,
            card: card.task,
            asker: names.asker,
            question: names.question,
            reach: REACH,
        }));
        decided(lay, numbers, piece, row.number, call.question);
        delegates.push(card.task).expect("one card beneath the chat per seeded question");
        subscriptions
            .push(t::Subscription {
                number: card.watch,
                kind: t::SubscriptionKind::Task { target: card.task, held: false, result: true },
            })
            .expect("one watch per card's deferral");
        let attempt = u32::try_from(row.attempt).expect("the chat's attempt fits the holding");
        let holding = t::HoldingState {
            escalated: Some(AskedAbove::Task(card.task)),
            deferral: Some(t::Deferral {
                until: t::DeferUntil::Task { task: card.task },
                words: concat(&[b"asked your person as task ", Decimal::of(card.task).as_bytes()]),
                since: at,
                attempt,
                condition: Some(card.watch),
                met: None,
            }),
            ..t::HoldingState::EMPTY
        };
        lines
            .push(t::QuestionLine { message: number, line, answer: None, resolution: None, holding: Some(holding) })
            .expect("one line per question the chat holds");
        inbox.push(word).expect("one word per question the chat holds");
        row.last_message = number;
        row.made = row.made.checked_add(1).expect("the seed's subtree size fits");
    }
    row.question_lines = lines.into_boxed();
    row.inbox = inbox.into_boxed();
    row.subscriptions = subscriptions.into_boxed();
    row.delegates = delegates.into_boxed();
}
