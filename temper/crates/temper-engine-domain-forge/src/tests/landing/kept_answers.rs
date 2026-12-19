//! A landing restored with a prepare answer it kept reads that answer, not asking for a prepare again.
use super::*;
use skein_forge::api::{Answer, Error, Op, Read};

const PREFIX: skein_forge::api::Commit = [9; 32];
const REPORT: &[u8] = br#"{"combined":[{"member":1,"by":"merge"}],"conflicts":[]}"#;

fn decision(requests: &[Request]) -> Option<policy::Decision> {
    for request in requests {
        if let Request::LandingDecision { task: 61, decision, .. } = request {
            return Some(*decision);
        }
    }
    None
}

#[test]
fn a_restored_landing_decides_by_the_answer_it_kept_before_asking_for_a_prepare() {
    // Each row restores a landing whose member was asked once, and says what it holds of that ask.
    for (name, kept, prefix) in [
        ("nothing kept and nothing on the forge asks again", false, None),
        ("an answer kept and its prefix not yet seen is read again, not asked for", true, None),
        ("an answer kept and its prefix on the forge takes the prefix", true, Some(PREFIX)),
    ] {
        let mut d = preparing_landing();
        let preparation = if kept { policy::Preparation::Idle } else { policy::Preparation::Absent };
        let mut heard = preparing_heard(Some(preparation));
        if kept {
            heard.outcomes = preparation::outcomes(REPORT, LIMITS.landing_members).expect("prepare report");
            heard.failure = REPORT.into();
        }
        outputs(&mut d, Event::StepLanding { task: 61, entry: 91, heard });
        read_preparing_member(&mut d);
        let requests = if kept {
            // The kept answer names the prefix, so the read of its branch is the whole of the round's reads.
            let (call, op) = fixtures::next_call(&mut d);
            assert_eq!(op, Op::Read(Read::Branch { branch: b"temper/1/l61".as_slice().into() }), "{name}");
            let answer = match prefix {
                Some(prefix) => Ok(Answer::Commit(prefix)),
                None => Err(Error::Missing),
            };
            fixtures::answer(&mut d, call, answer)
        } else {
            read_absent_prefix(&mut d)
        };
        let found = decision(&requests);
        match (kept, prefix) {
            (false, _) => assert!(matches!(found, Some(policy::Decision::Prepare { .. })), "{name}: {found:?}"),
            (true, None) => {
                assert!(
                    matches!(found, Some(policy::Decision::Wait { on: policy::Awaited::Read, .. })),
                    "{name}: a prefix still to appear is read again, not asked for: {found:?}"
                );
            }
            (true, Some(prefix)) => {
                assert!(!matches!(found, Some(policy::Decision::Prepare { .. })), "{name}: {found:?}");
                let row = d.landing.rows.get(&61).expect("round");
                assert_eq!(row.landing.members[0].candidate, Some(prefix), "{name}");
            }
        }
    }
}
