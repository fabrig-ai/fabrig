//! What a landed change's result says of its landing: where it ended and which run cleared it.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "ordinary expectations compose test rows and text"
)]
use super::verification_words;
use crate as forge;
use alloc::boxed::Box;
use skein_lib::Wall;
use temper_engine_domain_forge_change::State;
use temper_engine_domain_forge_tiers::Blame;

const MERGE: [u8; 32] = [0xab; 32];
const TIP: [u8; 32] = [0xcd; 32];
const BOUND: u32 = 512;

fn verification(tiers: Vec<forge::TierVerification>) -> forge::Verification {
    forge::Verification {
        repository: skein_forge::api::Repository { forge: 1, repository: 2 },
        commit: MERGE,
        changes: Box::new([5]),
        tiers: tiers.into(),
    }
}

fn judged(tier: &[u8], run: u64) -> forge::TierVerification {
    forge::TierVerification {
        tier: tier.into(),
        verdict: Some(forge::TierVerdict { run, blame: Blame::Cleared }),
        repaired: None,
    }
}

fn repaired(tier: &[u8], run: u64, by: Option<[u8; 32]>) -> forge::TierVerification {
    forge::TierVerification {
        tier: tier.into(),
        verdict: None,
        repaired: Some(forge::TierRepair { run, tip: TIP, by }),
    }
}

type Project = (bool, bool, bool);
type Row<'a> = (&'a str, &'a State, Option<&'a forge::Verification>, Project, &'a str);

fn said(state: &State, verification: Option<&forge::Verification>, project: Project) -> String {
    let (ends_at_landing, waits_landed, cancelled) = project;
    let words = verification_words(state, verification, ends_at_landing, waits_landed, cancelled, BOUND);
    String::from_utf8(words.into_vec()).expect("UTF-8 words")
}

#[test]
fn a_landed_changes_result_says_where_it_ended_and_what_cleared_it() {
    let landed = State::Landed { merge: MERGE, since: Wall::EPOCH };
    let uncleared = State::Uncleared { merge: MERGE };
    let cleared = State::Cleared { merge: MERGE };
    let one = verification(vec![judged(b"slow", 2)]);
    let two = verification(vec![judged(b"slow", 2), judged(b"second", 5)]);
    let mended = verification(vec![repaired(b"slow", 3, None)]);
    let mended_by = verification(vec![repaired(b"slow", 3, Some(TIP))]);
    let silent =
        verification(vec![forge::TierVerification { tier: b"slow".as_slice().into(), verdict: None, repaired: None }]);
    let rows: Vec<Row<'_>> = vec![
        (
            "a project that ends a change at its landing leaves the judging to after landing",
            &landed,
            None,
            (true, false, false),
            "Ended at landing; after landing judges it later.",
        ),
        ("a landing still verifying says nothing", &landed, Some(&one), (false, false, false), ""),
        (
            "a change given up when its project began ending changes at landing",
            &uncleared,
            None,
            (false, true, false),
            "Not cleared: its project now ends a change at its landing; after landing judges it later.",
        ),
        (
            "a change given up past the verification bound",
            &uncleared,
            None,
            (false, false, false),
            "Not cleared: no verdict within the verification bound.",
        ),
        (
            "a change cancelled while its landing was verifying",
            &uncleared,
            None,
            (false, true, true),
            "Not cleared: cancelled while verifying.",
        ),
        (
            "a cleared change names the run that cleared it",
            &cleared,
            Some(&one),
            (false, false, false),
            "Cleared by slow run 2.",
        ),
        (
            "each tier that judged it is named, one line each",
            &cleared,
            Some(&two),
            (false, false, false),
            "Cleared by slow run 2.\nCleared by second run 5.",
        ),
        (
            "a run that passed the failures blamed on it",
            &cleared,
            Some(&mended),
            (false, false, false),
            "Cleared by slow run 3, which passed the failures blamed on it.",
        ),
        (
            "the change that repaired it, by twelve digits of its commit",
            &cleared,
            Some(&mended_by),
            (false, false, false),
            "Cleared by slow run 3, which passed the failures blamed on it; repaired by cdcdcdcdcdcd.",
        ),
        ("a tier with no run to name is left out", &cleared, Some(&silent), (false, false, false), ""),
        ("a cleared change with no verification kept says nothing", &cleared, None, (false, false, false), ""),
    ];
    for (case, state, verification, project, expected) in rows {
        assert_eq!(said(state, verification, project), expected, "{case}");
    }
}
