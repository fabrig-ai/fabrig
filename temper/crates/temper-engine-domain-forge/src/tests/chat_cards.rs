//! A copy chat's judgement of one question is kept with the card it made, until the asker no longer holds it.
use crate::ChatCard;
use jig_domain_core_vocabulary::tasks;
use temper_protocol_reaches::{Class, Dial, Kind, Reach, Reason};

const CHAT: u64 = 10;
const CARD: u64 = 20;
const ASKER: u64 = 30;
const QUESTION: u64 = 4;

fn card() -> ChatCard {
    let reach = Reach {
        kind: Kind::Implementation,
        class: Class::MustAsk,
        reason: Reason::Kind,
        under: 0,
        sets: 0,
        matched: 0,
        dial: Dial::AsSet,
        words: None,
    };
    ChatCard { chat: CHAT, card: CARD, asker: ASKER, question: QUESTION, reach }
}

fn credit(number: u64, asked: tasks::Party, offer: Option<tasks::QuestionOffer>) -> tasks::QuestionCredit {
    tasks::QuestionCredit { number, answerer: tasks::Party::Task(CHAT), asked, line: 0, offer, passed: None }
}

fn offered() -> tasks::QuestionOffer {
    tasks::QuestionOffer {
        holder: tasks::EscalationHolder::Task(CHAT),
        since: skein_lib::Wall::EPOCH,
        relay: None,
        holding: None,
        context: None,
    }
}

#[test]
fn a_question_stays_judged_while_its_asker_holds_it_whatever_became_of_its_card() {
    let mut d = super::domain();
    assert!(!d.judged_question(CHAT, QUESTION), "nothing is judged before a card is made");
    d.keep_chat_card(card());
    for (question, judged) in [(QUESTION, true), (QUESTION.checked_add(1).unwrap(), false)] {
        assert_eq!(d.judged_question(CHAT, question), judged, "question {question}");
    }
    assert!(!d.judged_question(CHAT + 1, QUESTION), "another chat judged nothing");
    // The card's own ending is not what settles it: only the asker's credits are.
    let held = tasks::Party::Task(CHAT);
    let moved = tasks::Party::Person(1);
    let rows: [(Box<[tasks::QuestionCredit]>, bool); 6] = [
        (Box::new([credit(QUESTION, held, Some(offered()))]), false),
        (Box::new([credit(QUESTION, held, None)]), false),
        (Box::new([credit(QUESTION.checked_add(1).unwrap(), held, None)]), true),
        (Box::new([]), true),
        // A moved asker keeps the number, but now asks its person instead.
        (Box::new([credit(QUESTION, moved, None)]), true),
        (Box::new([credit(QUESTION, moved, Some(offered()))]), false),
    ];
    for (credits, settled) in rows {
        let cards = d.settled_cards(ASKER, &credits);
        assert_eq!(cards.as_slice() == [card()], settled, "{credits:?}");
        assert!(d.judged_question(CHAT, QUESTION), "listing the settled cards forgets none");
    }
    d.forget_chat_card(card());
    assert!(!d.judged_question(CHAT, QUESTION), "the forgotten card judges nothing");
    assert!(d.settled_cards(ASKER, &[]).is_empty());
}
