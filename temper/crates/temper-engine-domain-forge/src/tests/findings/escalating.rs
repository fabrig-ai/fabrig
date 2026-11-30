//! Finding membership follows the question, the holder and the clearing run (domain/escalations.md, 4–6).
use super::*;
use crate::findings::{Escalation, FindingCleared};

const TASK: u64 = 80;
const MAKER: Filer = Filer::Task(40);
const REPAIR: &[u8] = b"A repair goal";

fn fixture() -> Domain {
    let mut d = domain();
    for number in [4, 5] {
        let row = blamed_red(number, FindingState::New);
        d.commit_finding(&LIMITS, FindingWrite { row, erase: None }, &mut Queue::uncapped());
    }
    d
}

fn opened(d: &mut Domain, repair: Option<Box<[u8]>>) -> Queue<Request> {
    d.check_escalation(1, &[4, 5]).expect("two new findings");
    let mut out = Queue::uncapped();
    d.commit_escalation(
        &LIMITS,
        Escalation { task: TASK, project: 1, by: MAKER, findings: Box::new([4, 5]), repair, answered: false },
        &mut out,
    );
    out
}

#[test]
fn one_escalation_commit_writes_both_links_and_the_record_in_call_order() {
    let mut d = fixture();
    let out = opened(&mut d, Some(REPAIR.into()));
    let mut keys = List::with_capacity(3);
    for request in &out {
        if let Request::Save { record, .. } = request {
            keys.push(stored_key(record)).unwrap();
        }
    }
    assert_eq!(
        keys.as_slice(),
        &[
            Key::Finding { project: 1, number: 4 },
            Key::Finding { project: 1, number: 5 },
            Key::Escalation { task: TASK }
        ]
    );
    assert_eq!(&*d.escalation(TASK).expect("saved question").findings, &[4, 5]);
    for number in [4, 5] {
        let finding = d.finding(1, number).expect("saved finding");
        assert_eq!(finding.escalation, Some(TASK));
        assert_eq!(
            d.check_open_escalation(finding),
            Err(FindingRefusal::Words(
                format!("finding 1/{number} is in escalation 80, still open").into_bytes().into()
            ))
        );
    }
}

#[test]
fn clearing_and_owner_triage_drop_members_but_leave_the_open_question_until_it_ends() {
    let mut d = fixture();
    let mut out = opened(&mut d, Some(REPAIR.into()));
    // The run writes its cleared row with the old link, as `clearing::judged` does.
    let mut row = d.finding(1, 4).expect("finding").clone();
    row.cleared = Some(FindingCleared { run: 3, at: Wall::EPOCH });
    d.commit_finding(&LIMITS, FindingWrite { row, erase: None }, &mut out);
    assert_eq!(d.finding(1, 4).unwrap().escalation, None);
    assert_eq!(&*d.escalation(TASK).unwrap().findings, &[5]);
    let owner = d
        .prepare_triage_finding(Filer::Party(1), TriageFinding { project: 1, number: 5, act: Triage::Backlog })
        .unwrap();
    d.commit_finding(&LIMITS, owner, &mut out);
    assert_eq!(d.finding(1, 5).unwrap().escalation, None);
    assert!(d.escalation(TASK).unwrap().findings.is_empty());
    d.end_escalation(&LIMITS, TASK, Some(REPAIR), &mut out);
    assert!(d.escalation(TASK).is_none(), "an empty question confers no authorization");
}

#[test]
fn only_the_trimmed_repair_choice_keeps_links_without_holding_acts() {
    for (choice, report, kept) in [
        (Some(REPAIR), Some(b" \tA repair goal\n".as_slice()), true),
        (Some(REPAIR), Some(b"Backlog them".as_slice()), false),
        (None, Some(REPAIR), false),
        (Some(REPAIR), None, false),
    ] {
        let mut d = fixture();
        let choice = match choice {
            Some(words) => Some(words.into()),
            None => None,
        };
        let mut out = opened(&mut d, choice);
        d.end_escalation(&LIMITS, TASK, report, &mut out);
        match d.escalation(TASK) {
            Some(row) => assert!(kept && row.answered),
            None => assert!(!kept),
        }
        for number in [4, 5] {
            let row = d.finding(1, number).unwrap();
            assert_eq!(row.escalation, kept.then_some(TASK));
            assert_eq!(d.check_open_escalation(row), Ok(()));
        }
        if kept {
            d.consume_escalation(&LIMITS, TASK, &mut out);
            assert!(d.escalation(TASK).is_none());
            for number in [4, 5] {
                assert_eq!(d.finding(1, number).unwrap().escalation, None);
            }
        }
    }
}

#[test]
fn a_cleared_member_precedes_a_non_new_member_then_the_open_question_in_refusal_order() {
    let mut d = fixture();
    let mut out = opened(&mut d, Some(REPAIR.into()));
    let mut earlier = d.finding(1, 4).unwrap().clone();
    earlier.state = FindingState::Backlog;
    d.commit_finding(&LIMITS, FindingWrite { row: earlier, erase: None }, &mut out);
    assert_eq!(
        d.check_escalation(1, &[5, 4]),
        Err(FindingRefusal::Words(b"finding 1/4 is backlog, not new".as_slice().into()))
    );
    let mut later = d.finding(1, 5).unwrap().clone();
    later.cleared = Some(FindingCleared { run: 3, at: Wall::EPOCH });
    d.commit_finding(&LIMITS, FindingWrite { row: later, erase: None }, &mut out);
    assert_eq!(d.check_escalation(1, &[4, 5]), Err(FindingRefusal::Words(b"finding 1/5 is cleared".as_slice().into())));
    assert_eq!(d.finding(1, 4).unwrap().escalation, None);
    assert_eq!(d.finding(1, 5).unwrap().escalation, None);
}
