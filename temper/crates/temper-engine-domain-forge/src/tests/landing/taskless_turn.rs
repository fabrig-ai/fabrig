//! A turn left without its task by a restart reads the train's tip to learn whether its merge was made.
use super::*;
use skein_forge::api::{Answer, CommitMessage, Error, Op, Read};
use skein_lib::Set;

const TASK: u64 = 61;
const MEMBER: u64 = fixtures::CHANGE;
const OTHER: skein_forge::api::Commit = [8; 32];

/// What the ended turn tells: whether it read the tip back, the members still waiting and those landed.
#[derive(Debug, PartialEq)]
struct Ended {
    readback: bool,
    waiting: Box<[u64]>,
    landed: Box<[u64]>,
}

fn taskless_turn() -> Domain {
    let mut d = turn_fixture();
    assert_eq!(d.train_holder(REPO, b"main"), Some(TASK), "the turn holds its train");
    d.landing.rows.get_mut(&TASK).expect("turn").landing.round.merges = 1;
    let mut out = Queue::uncapped();
    d.link_landings(&Set::with_capacity(0), &env(), &mut out);
    assert!(out.is_empty(), "a turn with a merge asked keeps its row to read back");
    d
}

fn ended(requests: &[Request]) -> Option<Ended> {
    for request in requests {
        if let Request::LandingUnmade { task: TASK, readback, changes, landed, .. } = request {
            return Some(Ended { readback: *readback, waiting: changes.clone(), landed: landed.clone() });
        }
    }
    None
}

fn landed(members: &[u64]) -> Ended {
    Ended { readback: true, waiting: Box::new([]), landed: members.into() }
}

fn waiting(readback: bool, members: &[u64]) -> Ended {
    Ended { readback, waiting: members.into(), landed: Box::new([]) }
}

#[test]
fn a_taskless_turn_lands_its_members_only_where_the_trains_tip_shows_its_merge() {
    // The tip is read once; a tip elsewhere asks whether it holds the candidate.
    let ancestor = Ok(Answer::Commits { commits: Box::new([]), more: false });
    let beyond = Ok(Answer::Commits {
        commits: Box::new([CommitMessage { time: 0, id: OTHER, parents: Box::new([]), message: Box::new([]) }]),
        more: false,
    });
    for (name, tip, then, expected) in [
        ("tip at the candidate", Ok(Answer::Commit(fixtures::HEAD)), None, Some(landed(&[MEMBER]))),
        ("tip at the round's base", Ok(Answer::Commit(fixtures::BASE)), None, Some(waiting(false, &[MEMBER]))),
        ("branch missing", Err(Error::Missing), None, Some(waiting(false, &[MEMBER]))),
        ("tip past the candidate", Ok(Answer::Commit(OTHER)), Some(ancestor), Some(landed(&[MEMBER]))),
        ("tip elsewhere", Ok(Answer::Commit(OTHER)), Some(beyond), Some(waiting(true, &[MEMBER]))),
        ("tip unread", Err(Error::Unavailable), None, None),
    ] {
        let mut d = taskless_turn();
        outputs(&mut d, Event::CatchUp);
        let (call, op) = fixtures::next_call(&mut d);
        assert_eq!(op, Op::Read(Read::Branch { branch: b"main".as_slice().into() }), "{name}");
        let mut requests = fixtures::answer(&mut d, call, tip);
        if let Some(answer) = then {
            let (call, op) = fixtures::next_call(&mut d);
            assert_eq!(op, Op::Read(Read::Commits { before: OTHER, after: fixtures::HEAD, page: 1 }), "{name}");
            requests = fixtures::answer(&mut d, call, answer);
        }
        let found = ended(&requests);
        assert_eq!(found, expected, "{name}");
        let Some(found) = found else { continue };
        let row = d.landing(TASK).expect("ended turn");
        assert_eq!(row.landing.phase, policy::Phase::Cancelled, "{name}");
        assert_eq!(row.landing.members[0].landed.is_some(), !found.landed.is_empty(), "{name}");
        assert!(d.train_free(REPO, b"main"), "{name}: the ended turn frees its train");
        if found.landed.is_empty() {
            assert_eq!(d.landing_of(MEMBER), None, "{name}");
            assert!(
                matches!(
                    d.changes.get(&MEMBER).expect("member").change.state,
                    temper_engine_domain_forge_change::State::Ready { .. }
                ),
                "{name}: an unlanded member waits again"
            );
        }
    }
}
