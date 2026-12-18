//! An overturn names its project's decision: the numbers are each project's own (domain/forge/attention.md, 5).
use super::*;
use temper_protocol_reaches::{Class, Kind, Reach, Reason};

const PARTY: u64 = 7;
const REQUEST: Token = Token::new(90);
const ANSWER: Token = Token::new(91);

fn decision(project: u32, task: u64) -> Decided {
    Decided {
        project,
        number: 1,
        party: PARTY,
        task,
        at: Wall::from_nanos(100),
        question: Box::from(b"Which implementation?".as_slice()),
        options: Box::new([Box::from(b"Small".as_slice()), Box::from(b"Broad".as_slice())]),
        took: Some(0),
        why: Box::from(b"Fits the design".as_slice()),
        overturned: false,
        reach: Reach {
            kind: Kind::Implementation,
            class: Class::Ask,
            reason: Reason::Kind,
            dial: DialPosition::HandsOff,
            under: 0,
            sets: 0,
            matched: 0,
            words: None,
        },
        answered: None,
        goal: None,
    }
}

fn overturn(d: &mut Domain, project: u32, number: u32) -> Option<Answered> {
    outputs(d, Event::Overturn { request: REQUEST, token: ANSWER, party: PARTY, project, number });
    d.application_answer(ANSWER)
}

#[test]
fn two_projects_hold_a_decision_each_under_the_same_number_and_an_overturn_marks_only_the_named_one() {
    let mut d = domain();
    for row in [decision(1, 11), decision(2, 22)] {
        outputs(&mut d, Event::Restore { record: Stored::Decided(row) });
    }
    assert_eq!(overturn(&mut d, 2, 1), Some(Answered::Overturn(OverturnAnswer::Overturned)));
    assert!(d.decisions.get(&(2, 1)).expect("decision").overturned);
    assert!(!d.decisions.get(&(1, 1)).expect("decision").overturned, "the other project's decision 1 stays");
    assert_eq!(overturn(&mut d, 2, 1), Some(Answered::Overturn(OverturnAnswer::Already)));
    assert_eq!(overturn(&mut d, 3, 1), Some(Answered::Overturn(OverturnAnswer::Unknown)), "no decision in project 3");
    assert!(!d.decisions.get(&(1, 1)).expect("decision").overturned);
}
