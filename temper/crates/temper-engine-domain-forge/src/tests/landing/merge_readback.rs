//! A turn's made merge is settled by reading the train's tip, never by writing again.
use super::*;
use skein_forge::api::{Answer, Op, Read};
use skein_forge_client::{Made, Outcome};

fn step_landing(d: &mut Domain, entry: u64) -> Box<[Request]> {
    outputs(
        d,
        Event::StepLanding {
            task: 61,
            entry,
            heard: LandingHeard {
                push: PushHearing::Absent,
                job: None,
                outcomes: Box::new([]),
                dependencies: Box::new([]),
                held: Box::new([]),
                ended: Box::new([]),
                failure: Box::new([]),
                preparation: Some(policy::Preparation::Idle),
                released: false,
                cancelled: false,
                kept: Box::new([]),
            },
        },
    )
}

/// Answer the member's branch, then the train's branch, which is where a stale read stops the step.
fn read_to_main(d: &mut Domain, main: skein_forge::api::Commit) -> Box<[Request]> {
    let (call, op) = fixtures::next_call(d);
    assert_eq!(op, Op::Read(Read::Branch { branch: b"temper/51".as_slice().into() }));
    fixtures::answer(d, call, Ok(Answer::Commit(fixtures::HEAD)));
    let (call, op) = fixtures::next_call(d);
    assert_eq!(op, Op::Read(Read::Branch { branch: b"main".as_slice().into() }));
    fixtures::answer(d, call, Ok(Answer::Commit(main)))
}

#[test]
fn a_main_read_behind_the_made_merge_waits_for_the_read_and_writes_nothing_again() {
    let mut d = turn_fixture();
    turn_reviews(&mut d);
    assert!(has_landing_decision(
        &answer_open_round(&mut d),
        policy::Decision::Merge { member: 0, candidate: fixtures::HEAD }
    ));
    let mut settled = Queue::uncapped();
    domain::scripted_outcome(&mut d, &env(), 91, 61, Outcome::Made { made: Made::Set, found: false }, &mut settled);
    // The train's branch still shows main before the merge: temper's own write is not yet visible.
    assert!(step_landing(&mut d, 92).is_empty());
    let requests = read_to_main(&mut d, fixtures::BASE);
    let mut waited = None;
    for request in &requests {
        if let Request::LandingDecision {
            decision: policy::Decision::Wait { until, on: policy::Awaited::Read }, ..
        } = request
        {
            waited = Some(*until);
        }
        assert!(!matches!(request, Request::Call { op: Op::Write(_), .. }), "no second merge: {request:?}");
    }
    assert!(matches!(waited, Some(Some(_))), "a read wait with a deadline: {requests:?}");
    let row = d.landing(61).unwrap();
    assert_eq!(row.landing.round.merges, 1);
    assert!(row.landing.round.ending.is_none());
    for member in &row.landing.members {
        assert!(member.landed.is_none());
    }
    assert!(matches!(row.landing.phase, policy::Phase::Turn { .. }));
    // The tip then shows the candidate: the member is landed at its prefix, still on the one merge.
    let requests = turn_reviews_at(&mut d, 93, fixtures::HEAD);
    assert!(
        has_landing_decision(&requests, policy::Decision::Landed { member: 0, prefix: fixtures::HEAD }),
        "{requests:?}"
    );
    let row = d.landing(61).unwrap();
    assert_eq!(row.landing.members[0].landed, Some(fixtures::HEAD));
    assert_eq!(row.landing.round.merges, 1);
    assert_eq!(row.landing.round.ending, None);
}
