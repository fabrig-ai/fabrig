//! Rules cover paths at their judged head (domain/forge/change/gates.md, 2).
use super::*;
#[test]
fn setting_rules_count_every_number_as_touched() {
    assert_eq!(touched(true), Touched { sets: 0b11_1111, way_rules: 0, whole: true });
    assert_eq!(touched(false), Touched::UNKNOWN);
}

#[test]
fn covers_requires_the_branch_and_any_named_touched_set() {
    let repository = adopted();
    for (sets, branch, touched, expected) in [
        ([].as_slice(), b"main".as_slice(), Touched { sets: 0, way_rules: 0, whole: true }, true),
        ([1].as_slice(), b"main".as_slice(), touched(true), true),
        ([1].as_slice(), b"main".as_slice(), Touched::UNKNOWN, true),
        ([1].as_slice(), b"other".as_slice(), Touched::UNKNOWN, false),
    ] {
        let rule = settings::LandingRule {
            sets: sets.into(),
            pattern: GatePattern {
                segments: Box::new([b"branch".as_slice().into()]),
                last: GateLast::Exact(b"main".as_slice().into()),
            },
            enforce: true,
            ci: false,
            up_to_date: false,
            pull_request: true,
            gates: Box::new([]),
            approvals: Box::new([]),
        };
        assert_eq!(covers(&rule, &repository, branch, touched), expected, "{rule:?}, {branch:?}, {touched:?}");
    }
}
