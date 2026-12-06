//! The asker's credit, the holder's words and the decision passed to the person.
use super::{Laying, Numbers, piece as named_piece, tasks::activity};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::tasks as t;
use skein_lib::List;
use temper_engine_domain_forge::{
    self as forge,
    playground_story::{PieceState, Requester, Seed, SeedPiece},
};
use temper_protocol_reaches as reach;

struct Relay {
    chat: u64,
    passed: Option<t::Passed>,
}

fn through(seed: &Seed, numbers: &Numbers, piece: &SeedPiece) -> Option<Relay> {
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

pub(super) fn ask(
    lay: &mut Laying,
    row: &mut t::TaskRecord,
    seed: &Seed,
    numbers: &Numbers,
    piece: &SeedPiece,
    words: &[u8],
    choices: &[Box<[u8]>],
) {
    let entry = numbers.get(&piece.name);
    let number = numbers.question(&piece.name).expect("an asking piece has a numbered question");
    let at = row.last_activity;
    let person = numbers.site().person;
    let answerer = t::Party::Person(person);
    let from = t::Party::Task(row.number);
    let line = activity(
        lay,
        row,
        at,
        t::Line::Words {
            message: number,
            by: from,
            kind: t::MessageKind::Question,
            words: choice_words(words, choices),
        },
    );
    let (asked, passed) = match through(seed, numbers, piece) {
        Some(relay) => (t::Party::Task(relay.chat), relay.passed),
        None => (answerer, None),
    };
    row.questions = Box::new([t::QuestionCredit { number, answerer, asked, line, offer: None, passed }]);
    row.asked_requester = true;
    let task = match asked {
        t::Party::Task(chat) => chat,
        t::Party::Person(_) | t::Party::Deployment { .. } => row.number,
    };
    let ordinal = entry.decision.expect("an asking piece has a numbered decision");
    let decision = numbers.site().last_decision.checked_add(ordinal).expect("project decision numbers fit");
    lay.forge(forge::Stored::Decided(forge::Decided {
        project: row.project,
        number: decision,
        party: person,
        task,
        at,
        question: Box::from(words),
        options: Box::new([]),
        took: None,
        why: Box::new([]),
        overturned: false,
        reach: reach::Reach {
            kind: reach::Kind::Implementation,
            class: reach::Class::MustAsk,
            reason: reach::Reason::Always,
            under: 0,
            sets: 0,
            matched: 0,
            dial: reach::Dial::AsSet,
            words: None,
        },
        answered: Some(forge::DecisionAnswer { asker: row.number, question: number, head: None }),
        suggestion: Some(forge::Suggestion { options: Box::from(choices), took: 0, why: Box::new([]) }),
        goal: None,
    }));
}

// Needs you and the task read the question's ordinary `Choice:` lines.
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

pub(super) fn inbox(lay: &mut Laying, row: &mut t::TaskRecord, seed: &Seed, numbers: &Numbers, chat: &[u8]) {
    let mut inbox = List::uncapped();
    let mut lines = List::uncapped();
    for piece in &seed.pieces {
        let (question, choices) = match &piece.state {
            PieceState::Asking { question, choices } => (question, choices),
            PieceState::Waiting
            | PieceState::Running
            | PieceState::Checking { .. }
            | PieceState::Landed { .. }
            | PieceState::Ended { .. } => continue,
        };
        let Some(relay) = through(seed, numbers, piece) else { continue };
        if relay.chat != numbers.get(chat).task {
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
        // A spoken question is read at the chat's own activity position.
        let line = activity(
            lay,
            row,
            at,
            t::Line::Words {
                message: word.number,
                by: word.from,
                kind: t::MessageKind::Question,
                words: word.words.clone(),
            },
        );
        lines
            .push(t::QuestionLine {
                message: number,
                line,
                answer: None,
                resolution: None,
                holding: None,
                held_until: None,
            })
            .expect("one line per question the chat passed to the person");
        inbox.push(word).expect("one word per question the chat holds");
        row.last_message = number;
    }
    row.question_lines = lines.into_boxed();
    row.inbox = inbox.into_boxed();
}
