//! Verdict presentation from retained policy facts.
use super::*;

fn verdict(blames: Box<[p::Blame]>, failing: p::Failures) -> p::Verdict {
    p::Verdict { number: 3, tip: [9; 32], key: [9; 32], failing, landings: blames, flakes: Box::new([]) }
}

#[test]
fn singular_verdicts_name_one_test_and_one_landing() {
    let failures = p::Failures::Tests(Box::new([Box::from(b"no-break".as_slice())]));
    let red = verdict(Box::new([p::Blame::Owns(failures.clone())]), failures);
    assert_eq!(verdict_summary(b"slow", &red).as_ref(), b"Tier slow run 3: red, 1 test failing, blamed on 1 landing");
}

#[test]
fn green_verdicts_count_the_cleared_landings() {
    for (count, expected) in [
        (0, b"Tier slow run 3: green, cleared 0 landings".as_slice()),
        (1, b"Tier slow run 3: green, cleared 1 landing"),
        (2, b"Tier slow run 3: green, cleared 2 landings"),
    ] {
        let mut landings = List::with_capacity(count);
        for _ in 0..count {
            landings.push(p::Blame::Cleared).unwrap();
        }
        let green = verdict(landings.into_boxed(), p::Failures::Tests(Box::new([])));
        assert_eq!(verdict_summary(b"slow", &green).as_ref(), expected);
    }
}

#[test]
fn owned_verdicts_name_each_test_its_commit_and_change() {
    const COMMIT: [u8; 32] = [9; 32];
    const MEMBER: u64 = 8;
    for (ids, expected) in [
        (
            &[b"no-break".as_slice()][..],
            b"Tier slow run 3: red, 1 test failing, blamed on 1 landing\n0909090909090909090909090909090909090909090909090909090909090909 owns: \"no-break\"; change show 8".as_slice(),
        ),
        (
            &[b"suite.alpha".as_slice(), b"suite.beta"][..],
            b"Tier slow run 3: red, 2 tests failing, blamed on 1 landing\n0909090909090909090909090909090909090909090909090909090909090909 owns: \"suite.alpha\"; change show 8\n0909090909090909090909090909090909090909090909090909090909090909 owns: \"suite.beta\"; change show 8".as_slice(),
        ),
    ] {
        let mut tests = List::with_capacity(u32::try_from(ids.len()).unwrap());
        for id in ids {
            tests.push(Box::from(*id)).unwrap();
        }
        let failures = p::Failures::Tests(tests.into_boxed());
        let blame = p::Blame::Owns(failures.clone());
        let red = verdict(Box::new([blame.clone()]), failures);
        let landing = crate::TierPostedLanding { commit: COMMIT, blame, change: Some(MEMBER) };
        assert_eq!(posted_words(b"slow", &red, &[landing], None).as_ref(), expected);
    }
}

#[test]
fn inherited_failures_blame_no_landing_and_many_stays_explicit() {
    let failures = p::Failures::Tests(Box::new([Box::from(b"inherited".as_slice())]));
    let red = verdict(Box::new([p::Blame::Cleared]), failures);
    assert_eq!(
        verdict_summary(b"slow", &red).as_ref(),
        b"Tier slow run 3: red, 1 test failing, blamed on 0 landings; 1 inherited test"
    );
    let many = verdict(Box::new([p::Blame::Suspect(p::Failures::Many)]), p::Failures::Many);
    assert_eq!(
        verdict_summary(b"slow", &many).as_ref(),
        b"Tier slow run 3: red, many tests failing, blamed on 1 landing"
    );
}

#[test]
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "literal report expectations use ordinary test containers and text"
)]
fn a_many_verdict_names_its_report_after_its_attributions() {
    let red = verdict(Box::new([p::Blame::Owns(p::Failures::Many)]), p::Failures::Many);
    let landings =
        [crate::TierPostedLanding { commit: [9; 32], blame: p::Blame::Owns(p::Failures::Many), change: Some(8) }];
    let many = p::ManyTests {
        tests: (0_u8..16).map(|at| format!("suite::t{at:02}").into_bytes().into_boxed_slice()).collect(),
        more: 21,
        cut: false,
    };
    let ids = (0_u8..16).map(|at| format!("\"suite::t{at:02}\"")).collect::<Vec<_>>().join(", ");
    let without = posted_words(b"main", &red, &landings, None);
    let expected = format!("{}\nIts report names: {ids} and 21 more.", core::str::from_utf8(&without).unwrap());
    assert_eq!(posted_words(b"main", &red, &landings, Some(&many)).as_ref(), expected.as_bytes());
    let escaped = p::ManyTests { tests: Box::new([b"a\nb\r\\\"".as_slice().into()]), more: 0, cut: true };
    assert!(
        posted_words(b"main", &red, &landings, Some(&escaped))
            .ends_with(b"\nIts report names: \"a\\nb\\r\\\\\\\"\" and more, its report cut at the read's bound.")
    );
    let empty = p::ManyTests { tests: Box::new([]), more: 21, cut: true };
    assert_eq!(posted_words(b"main", &red, &landings, Some(&empty)), without);
}

#[test]
fn quotes_and_line_breaks_keep_an_id_in_one_attribution_line() {
    assert_eq!(report_id(b"a\nb\r\\\"").as_ref(), b"\"a\\nb\\r\\\\\\\"\"");
}
