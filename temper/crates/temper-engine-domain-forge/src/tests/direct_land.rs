//! A direct change's land job: what its answer says of the landing, and how a lost answer is settled.
use super::*;
use crate::tests::{env, fixtures, outputs};
use crate::writes::{Actor, Operation, Sender};
use skein_codec::Record as _;
use skein_forge::api::Commit;
use temper_engine_domain_forge_change as change;
use temper_protocol_worker_wire::v1;

const REPO: skein_forge::api::Repository = skein_forge::api::Repository { forge: 1, repository: 2 };
const TIP: Commit = [5; 32];
const LANDED: Commit = [6; 32];
const CHILD: u64 = 77;

fn answer(record: &v1::LandAnswer) -> Box<[u8]> {
    record.encode(&v1::CEILINGS).expect("a bounded land answer")
}

/// The job's end names the landing: its answer is read as a landing, a conflict, a stale tip or a fault; a job
/// lost with its worker is no answer, and a job that failed holds the change with its words.
#[test]
fn a_land_jobs_end_says_what_became_of_the_landing() {
    let landed = answer(&v1::LandAnswer::Landed(v1::Commit { commit: LANDED }));
    let conflict = answer(&v1::LandAnswer::Conflict(v1::Files {
        files: List::from_boxed(Box::new([Box::from(b"a.md".as_slice())])),
    }));
    let stale = answer(&v1::LandAnswer::Stale(v1::LandStale { tip: Some([9; 32]) }));
    let passed = change::Status::Passed;
    let failed = change::Status::Failed;
    let invalid: Box<[u8]> = Box::from(b"not an answer".as_slice());
    let write_refused: Box<[u8]> = Box::from(b"write refused".as_slice());
    for (status, lost, words, land, failure) in [
        (passed, false, landed, change::DirectLand::Landed { commit: LANDED, tip: TIP, merged: None }, None),
        (passed, false, conflict, change::DirectLand::Conflict, None),
        (passed, false, stale, change::DirectLand::Stale, None),
        (passed, false, invalid, change::DirectLand::Failed, Some("its land job failed: invalid answer")),
        (failed, true, write_refused.clone(), change::DirectLand::Lost, None),
        (failed, false, write_refused, change::DirectLand::Failed, Some("its land job failed: write refused")),
    ] {
        let mut row = fixtures::opening_row();
        direct_land::ended(&mut row, TIP, status, lost, &words);
        assert_eq!(row.land, Some(land), "{status:?} lost {lost}");
        let actual = row.producer_failure.as_deref();
        assert_eq!(
            actual,
            match failure {
                Some(words) => Some(words.as_bytes()),
                None => None,
            },
            "{land:?}"
        );
        let expected = if failure.is_some() { change::Status::Failed } else { row.delegate_status };
        assert_eq!(row.delegate_status, expected);
    }
}

/// The leased push identifies a landing though its answer was lost: a confirmed push of the job at the tip it
/// was asked is the landing, a push still owed leaves it open, and no push leaves the row's own word.
#[test]
fn a_lost_answer_is_settled_from_the_jobs_confirmed_push() {
    let mut d = fixtures::adopted_domain();
    let mut row = fixtures::opening_row();
    row.base = Box::from(b"main".as_slice());
    row.delegate = Some((CHILD, change::Delegate::Land { tip: TIP, upstream: None }));
    let name = writes::branch(&env().limits, REPO, &row.base).expect("the base branch");
    let limits = env().limits;
    outputs(
        &mut d,
        Event::Restore { record: Stored::BranchHead(BranchHead { name: name.clone(), commit: TIP, owned: true }) },
    );
    assert_eq!(direct_land::receipt(&d, &row, &limits), None);
    let sender = Sender::Attempt { task: CHILD, attempt: 1 };
    let mut out = Queue::uncapped();
    d.admit(&name, Operation::Push { before: Some(TIP), after: LANDED }, sender, &mut out).expect("admitted");
    assert_eq!(direct_land::receipt(&d, &row, &limits), None, "the push is still owed");
    d.observe(&name, Some(LANDED), Actor::Writer, env().wall, &mut out);
    let landed = change::DirectLand::Landed { commit: LANDED, tip: TIP, merged: None };
    assert_eq!(direct_land::receipt(&d, &row, &limits), Some(landed), "the confirmed push is the landing");
    row.delegate = Some((CHILD, change::Delegate::Land { tip: [8; 32], upstream: None }));
    assert_eq!(direct_land::receipt(&d, &row, &limits), None, "a push from another tip is not this landing");
}
