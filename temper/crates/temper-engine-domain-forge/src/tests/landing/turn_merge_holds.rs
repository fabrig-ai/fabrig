//! A turn whose merge is never made within its round's bound holds, saying what the forge last read.
use super::*;
use skein_forge::api::{Answer, Error};
use skein_forge_client::Outcome;

fn read_open_round(d: &mut Domain) -> Box<[Request]> {
    let (call, _) = fixtures::next_call(d);
    let requests = fixtures::answer(d, call, Ok(Answer::Pull(open_round_pull(fixtures::BASE))));
    ordinary_turn_paths(d, requests)
}

#[test]
fn a_turn_holds_after_its_merges_end_unmade_with_the_last_outcome_and_the_reads() {
    let merge = policy::Decision::Merge { member: 0, candidate: fixtures::HEAD };
    let attempts = env().limits.client.write_attempts;
    let bound = u64::from(attempts);
    for (outcome, why) in
        [(Outcome::Failed(Error::Timeout), "forge timed out"), (Outcome::Withdrawn, "withdrawn before completion")]
    {
        let mut d = turn_fixture();
        turn_reviews(&mut d);
        // Each merge effect the turn asks ends without the forge having made it.
        for entry in 91..91 + bound {
            if entry > 91 {
                turn_reviews_at(&mut d, entry, fixtures::BASE);
            }
            assert!(has_landing_decision(&read_open_round(&mut d), merge), "{why}: merge {entry}");
            domain::scripted_outcome(&mut d, &env(), entry, 61, outcome, &mut Queue::uncapped());
        }
        assert_eq!(d.landing(61).expect("turn").landing.round.merges, attempts, "{why}");
        turn_reviews_at(&mut d, 91 + bound, fixtures::BASE);
        let requests = read_open_round(&mut d);
        assert!(has_landing_decision(&requests, policy::Decision::Hold(policy::Hold::Turn)), "{why}: {requests:?}");
        let row = d.landing(61).expect("held turn");
        assert_eq!(row.landing.round.merges, attempts, "{why}: no merge beyond the bound");
        assert!(matches!(row.landing.phase, policy::Phase::Held { why: policy::Hold::Turn, .. }), "{why}");
        let expected = skein_lib::bytes::concat(&[
            b"turn: merge of #2: ",
            why.as_bytes(),
            b"; read #2 open, ",
            &row.landing.branch,
            b" at ",
            &commit_text(&fixtures::BASE),
        ]);
        assert_eq!(d.landing_hold_reason(row), Some(expected), "{why}");
    }
}
