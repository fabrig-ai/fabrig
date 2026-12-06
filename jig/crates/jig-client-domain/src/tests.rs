mod carried;
mod ended;
mod fixtures;
mod limits;
mod reads;
mod requests;
mod text;
mod versions;
mod watches;

/// Each compact phase selects its task query class (jig/docs/design/client/domain/testing.md, 4).
#[test]
fn every_task_phase_has_its_query_class() {
    use crate::contract::{Phase, PhaseClass};
    for (phase, class) in [
        (Phase::Waiting, PhaseClass::Waiting),
        (Phase::Idle, PhaseClass::Working),
        (Phase::Due, PhaseClass::Working),
        (Phase::Preparing, PhaseClass::Working),
        (Phase::Claimed, PhaseClass::Working),
        (Phase::Running, PhaseClass::Working),
        (Phase::BackingOff, PhaseClass::Working),
        (Phase::Active, PhaseClass::Working),
        (Phase::Closing, PhaseClass::Closing),
        (Phase::Held, PhaseClass::Held),
        (Phase::Ended, PhaseClass::Ended),
        (Phase::Done, PhaseClass::Ended),
        (Phase::Failed, PhaseClass::Ended),
        (Phase::Cancelled, PhaseClass::Ended),
    ] {
        assert_eq!(phase.class(), class, "{phase:?}");
    }
}

/// A party cannot create a job (jig/docs/design/client/domain/contract/documents.md, 7).
#[test]
fn create_naming_a_job_is_refused_as_not_offered() {
    use crate::contract::{self as c, Admission, Executor, Refusal};
    for offer in [Admission::Allowed, Admission::Refused(Refusal::Unknown)] {
        assert_eq!(
            c::admission::creation(&offer, Executor::Job { kind: 7 }, 0, None),
            Admission::Refused(Refusal::NotOffered)
        );
    }
}

#[test]
fn a_name_amendment_needs_no_client_authority_comparison() {
    use crate::contract as c;
    use skein_lib::List;
    let before = c::AuthorityDocument {
        cut: true, // A clipped authority suffices when nothing is being widened.
        authority: c::Authority {
            models: None,
            tools: 0,
            grants: List::with_capacity(0),
            delegation: c::Delegation { kinds: List::with_capacity(0), tasks: 0, depth: 0 },
            spend: 0,
            deadline: None,
            notes: 0,
            note_resources: List::with_capacity(0),
        },
    };
    let offer = c::Admission::Bounded {
        within: c::Bounds::Amend {
            budget_left: 0,
            grants: List::with_capacity(0),
            implications: List::with_capacity(0),
            authority: Box::new(before.clone()),
            ceiling: Box::new(before.clone()),
        },
        beyond: c::Beyond::Refused(c::Refusal::NotOffered),
    };
    let change = c::Amendment {
        cadence: None,
        addressed: None,
        spec: None,
        wake: None,
        dependencies: None,
        authority: None,
        instructions: None,
        tracked: None,
        llm: None,
        name: Some(c::Text::new(b"Away mode".as_slice().into(), c::TASK_NAME_BYTES).unwrap()),
    };
    assert_eq!(c::admission::amendment(&offer, &change, &before), c::Admission::Allowed);
    let refused = c::Admission::Refused(c::Refusal::Unknown);
    assert_eq!(c::admission::amendment(&refused, &change, &before), refused);
}
