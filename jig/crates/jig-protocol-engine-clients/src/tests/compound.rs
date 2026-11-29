use super::fixtures as f;
use crate::translate::{asks, operations};
use jig_client_protocol_wire as w;
use jig_domain_people as p;
use skein_lib::List;
const PROJECT: u32 = 3;
const OTHER_PROJECT: u32 = 4;
const TASK: u64 = 8;
const FIRST_MESSAGE: u64 = 19;
fn compound(project: u32, stop_project: u32) -> w::Ask {
    let values = [
        w::Operation::Message(w::Message { project, task: TASK, words: b"words".as_slice().into() }),
        w::Operation::Stop(w::Stop {
            project: stop_project,
            task: TASK,
            reason: Box::from(b"Parking the task".as_slice()),
        }),
    ];
    f::compound(project, &values)
}
#[test]
fn a_compound_reaches_the_people_child_in_order() {
    let mut expected = List::with_capacity(2);
    expected
        .push(jig_domain_contract::ops::Op::Message {
            task: TASK,
            words: b"words".as_slice().into(),
            kind: jig_domain_contract::ops::MessageKind::Words,
        })
        .unwrap();
    expected
        .push(jig_domain_contract::ops::Op::Stop { task: TASK, reason: Box::from(b"Parking the task".as_slice()) })
        .unwrap();
    assert_eq!(
        asks::ask(compound(PROJECT, PROJECT), &f::models(), &f::wire()),
        Ok(jig_domain_people::PartyIntent {
            scope: jig_domain_contract::requests::ApplicationScope::Project(PROJECT),
            ops: expected,
            compound: true
        })
    );
}
#[test]
fn a_compound_operation_naming_another_project_is_refused_at_its_place() {
    let limits = f::wire();
    let answer = operations::refused(&compound(PROJECT, OTHER_PROJECT), &limits).unwrap().unwrap();
    let w::Final::Refused(value) = f::final_record(answer, &limits) else { panic!("refusal") };
    assert_eq!(value.at, Some(1));
    assert_eq!(
        (&value.refusal),
        &w::Refusal::Malformed(w::RefusalMalformed { at: 1, why: w::Malformed::ProjectMismatch })
    );
}
#[test]
fn a_compound_refusal_names_its_first_failing_place() {
    let limits = f::wire();
    let w::Final::Refused(value) =
        f::translated(&p::Reply::Outcome(p::Outcome::CompoundRefused { at: 1, why: p::Refusal::Unknown }), &limits)
    else {
        panic!("refusal")
    };
    assert_eq!(value.at, Some(1));
    assert_eq!((&value.refusal), &w::Refusal::Unknown);
}
#[test]
fn a_compound_answer_keeps_its_message_and_operation_count() {
    let limits = f::wire();
    let value = f::translated(
        &p::Reply::Outcome(p::Outcome::Compound { project: PROJECT, operations: 2, first_message: FIRST_MESSAGE }),
        &limits,
    );
    let expected = w::DocumentOutcome::Compound(w::OutcomeCompound {
        project: PROJECT,
        operations: 2,
        first_message: FIRST_MESSAGE,
    });
    let w::Final::Done(value) = value else {
        panic!("done");
    };
    assert_eq!((&value.outcome), &w::Outcome::Document(w::OutcomeDocument { value: expected }));
}
