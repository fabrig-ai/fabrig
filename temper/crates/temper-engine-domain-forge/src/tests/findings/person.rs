//! A party's answer to an integrated claim's acceptance (domain/finding-proofs.md, 7 and 9): who may answer,
//! what an answer closes or returns, and when an unanswered ask is raised.
use super::*;
use crate::findings::{
    AnswerFinding, ClaimIntegration, FindingAsk, FindingClaim, FindingProved, HOLDING_RAISE_AFTER, ask_owners,
};
use crate::{FindingRefusal, ProofEvidence, ProvedPerson};

const CLAIM: u32 = 3;
const ASKED: u64 = 8;
const OWNER: u64 = 1;
const SINCE: Wall = Wall::EPOCH;
const NOW: Wall = Wall::from_nanos(10);
/// An ask addressed to a party is raised a holding's raise time after its start.
const DUE: Wall = Wall::from_nanos(HOLDING_RAISE_AFTER);

fn words(text: &str) -> FindingRefusal {
    FindingRefusal::Words(text.as_bytes().into())
}

/// A claimed feedback finding, integrated, whose acceptance is the asked party's, or the owners' where none.
fn asked(party: Option<u64>) -> Domain {
    let mut d = domain();
    let mut row = blamed_red(1, FindingState::Claimed);
    row.kind = FindingKind::Feedback;
    row.blame = None;
    row.claims = CLAIM;
    row.claim = Some(FindingClaim {
        number: CLAIM,
        change: 404,
        pull: None,
        repository: skein_forge::api::Repository { forge: 1, repository: 2 },
        branch: b"main".as_slice().into(),
        commits: Box::new([[0x12; 32]]),
        test: None,
        integrated: Some(ClaimIntegration { commit: [0x12; 32], at: SINCE }),
        sources: Box::new([]),
        missed: Box::new([]),
    });
    match party {
        Some(party) => {
            row.ask = Some(FindingAsk {
                claim: CLAIM,
                asked: Some(party),
                since: SINCE,
                due: Some(DUE),
                raised: false,
                why: None,
            });
        }
        None => ask_owners(&mut row, SINCE, b"the flake's rate is unknown".as_slice().into()),
    }
    d.keep_finding_row(&LIMITS, row);
    d
}

fn answer(
    d: &Domain,
    party: u64,
    owner: bool,
    claim: Option<u32>,
    accept: bool,
    why: Option<&[u8]>,
) -> Result<FindingWrite, FindingRefusal> {
    let call = AnswerFinding {
        project: 1,
        number: 1,
        claim,
        accept,
        why: match why {
            Some(why) => Some(Box::from(why)),
            None => None,
        },
    };
    d.prepare_answer_finding(call, party, owner, NOW)
}

#[test]
fn the_asked_party_closes_the_finding_with_their_evidence() {
    let d = asked(Some(ASKED));
    let row = answer(&d, ASKED, false, None, true, None).unwrap().row;
    assert_eq!((row.state, row.closed(), &row.ask), (FindingState::Claimed, true, &None));
    assert_eq!(
        row.proved,
        Some(FindingProved { claim: CLAIM, at: NOW, evidence: ProofEvidence::Person(ProvedPerson { party: ASKED }) })
    );
    assert_eq!(row.pending_ask(), None, "a closed finding awaits nothing");
}

#[test]
fn a_rejection_returns_the_finding_new_with_the_reason_and_keeps_its_claims_count() {
    let d = asked(Some(ASKED));
    let row = answer(&d, ASKED, false, Some(CLAIM), false, Some(b"The reset still fails")).unwrap().row;
    assert_eq!((row.state, &row.claim, &row.ask, row.claims), (FindingState::New, &None, &None, CLAIM));
    assert_eq!((row.goal, row.hander, row.why.as_deref()), (None, None, Some(b"The reset still fails".as_slice())));
    assert!(!row.closed());
}

#[test]
fn an_answer_the_ask_does_not_take_is_refused_and_changes_nothing() {
    let d = asked(Some(OWNER));
    let before = d.finding(1, 1).unwrap().clone();
    for (party, claim, accept, expected) in [
        (ASKED, None, true, "finding 1/1's acceptance is party 1's"),
        (OWNER, Some(CLAIM - 1), true, "finding 1/1's claim changed: read it again"),
        (OWNER, Some(CLAIM), false, "why"),
    ] {
        assert_eq!(answer(&d, party, party == OWNER, claim, accept, None).err(), Some(words(expected)));
    }
    let long = [b'x'; 201];
    assert_eq!(answer(&d, OWNER, true, None, false, Some(&long)).err(), Some(words("why")));
    assert_eq!(d.finding(1, 1), Some(&before), "a refusal changes nothing");
    let mut d = d;
    let closed = answer(&d, OWNER, true, None, true, None).unwrap().row;
    d.keep_finding_row(&LIMITS, closed);
    assert_eq!(answer(&d, OWNER, true, None, true, None).err(), Some(words("finding 1/1 awaits no acceptance")));
}

#[test]
fn an_ask_the_automatic_proof_cannot_answer_is_the_owners_with_its_reason_and_no_one_elses() {
    let d = asked(None);
    let row = d.finding(1, 1).unwrap();
    let ask = row.pending_ask().expect("the owners are asked");
    assert_eq!(
        (ask.claim, ask.asked, ask.due, ask.why.as_deref()),
        (CLAIM, None, None, Some(b"the flake's rate is unknown".as_slice()))
    );
    assert_eq!(
        answer(&d, ASKED, false, None, true, None).err(),
        Some(words("finding 1/1's acceptance is the project's owners'"))
    );
    let closed = answer(&d, OWNER, true, Some(CLAIM), true, None).unwrap().row;
    let evidence = match closed.proved {
        Some(proved) => Some(proved.evidence),
        None => None,
    };
    assert_eq!(evidence, Some(ProofEvidence::Person(ProvedPerson { party: OWNER })));
}

#[test]
fn an_unanswered_ask_is_raised_once_at_its_due_instant_and_only_then() {
    let mut d = asked(Some(ASKED));
    let due = DUE;
    let ask = |d: &Domain| d.finding(1, 1).unwrap().ask.clone().unwrap();
    d.raise_finding_ask(&LIMITS, 1, 1, Wall::from_nanos(HOLDING_RAISE_AFTER.saturating_sub(1)), &mut Queue::uncapped());
    assert_eq!((ask(&d).raised, ask(&d).due), (false, Some(due)), "not before its due instant");
    d.raise_finding_ask(&LIMITS, 1, 1, due, &mut Queue::uncapped());
    assert_eq!((ask(&d).raised, ask(&d).due, ask(&d).asked), (true, None, Some(ASKED)), "raised at its due instant");
}
