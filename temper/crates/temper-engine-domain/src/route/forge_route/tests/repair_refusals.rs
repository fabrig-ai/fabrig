//! A change that repairs a landing names one red in a tier of its own base, or is refused in words.
use super::{SHA1, adopted, restore_forge, task_change_row, two_forges};
use crate::route::forge_route::{ChangeRefused, forge};
use temper_engine_domain_forge_tiers::{Blame, Failures};

const TASK: u64 = 60;

/// What a restored verification of the landing says of its tier and its live change.
enum Verified {
    /// No verification keeps the landing.
    Nowhere,
    /// A tier judged it, naming this blame; its live change lands on this branch.
    By(Blame, &'static [u8]),
}

/// A row: its name, what keeps the landing, the base the repair asks, and the refusal it earns, if any.
type Row = (&'static str, Verified, &'static [u8], Option<&'static [u8]>);

fn blamed() -> Blame {
    Blame::Owns(Failures::Tests(Box::new([b"suite.alpha".as_slice().into()])))
}

#[test]
fn a_repair_names_a_landing_that_is_red_in_a_tier_of_its_base_or_is_refused_in_words() {
    let rows: [Row; 5] = [
        (
            "no verification keeps it",
            Verified::Nowhere,
            b"main",
            Some(b"repairs: abcdef0123456789abcdef0123456789abcdef01 is no live landing of temper's in org/repo."),
        ),
        (
            "every tier cleared it",
            Verified::By(Blame::Cleared, b"main"),
            b"main",
            Some(b"repairs: abcdef0123456789abcdef0123456789abcdef01 is red in no tier."),
        ),
        (
            "a tier blamed it on another branch",
            Verified::By(blamed(), b"main"),
            b"release",
            Some(b"repairs: abcdef0123456789abcdef0123456789abcdef01 landed into main, not release."),
        ),
        ("a tier blamed it", Verified::By(blamed(), b"main"), b"main", None),
        ("a tier suspects it", Verified::By(Blame::Suspect(Failures::Many), b"main"), b"main", None),
    ];
    for (name, verified, base, refusal) in rows {
        let (mut domain, env) = two_forges();
        let repository = adopted(1);
        if let Verified::By(blame, landed) = verified {
            let mut row = task_change_row(TASK, Some(1));
            row.repository = repository.provider;
            row.base = landed.into();
            restore_forge(&mut domain, &env, forge::Stored::Change(Box::new(row)));
            let verdict = forge::TierVerdict { run: 1, blame };
            let tiers = Box::new([forge::TierVerification {
                tier: b"slow".as_slice().into(),
                verdict: Some(verdict),
                repaired: None,
            }]);
            let record =
                forge::Verification { repository: repository.provider, commit: SHA1, changes: Box::new([TASK]), tiers };
            restore_forge(&mut domain, &env, forge::Stored::Verification(record));
        }
        let change =
            crate::ChangeCall { repairs: Some(SHA1), ..crate::ChangeCall::words(b"Fix".as_slice().into(), None) };
        let asked =
            temper_engine_domain_procedures::change::change_repairs(&domain.forge, &env, &change, &repository, base);
        match (asked, refusal) {
            (Ok(()), None) => {}
            (Err(ChangeRefused::Words(words)), Some(expected)) => {
                assert_eq!(words.as_ref(), expected, "{name}");
            }
            (other, expected) => panic!("{name}: {other:?} for {expected:?}"),
        }
    }
}
