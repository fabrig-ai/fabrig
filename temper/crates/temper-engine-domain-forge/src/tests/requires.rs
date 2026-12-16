//! Procedure waits from covering landing rules (temper/docs/design/domain/forge/change/gates.md, 2).
use super::*;
use crate::{settings, tests::fixtures::opening_row};

const ALL: Requires = Requires { ci: true, up_to_date: true, pull_request: true };
const PULL_ONLY: Requires = Requires { ci: false, up_to_date: false, pull_request: true };
const DIRECT: Requires = Requires { pull_request: false, ..PULL_ONLY };
const MAIN: &[u8] = b"main";

fn template(repository: &Repository, last: GateLast, requires: Requires) -> settings::LandingRule {
    settings::LandingRule {
        sets: Box::new([]),
        pattern: GatePattern {
            segments: Box::new([
                Box::from(b"forge".as_slice()),
                repository.host.clone(),
                repository.owner.clone(),
                repository.name.clone(),
                Box::from(b"branch".as_slice()),
            ]),
            last,
        },
        gates: Box::new([]),
        enforce: false,
        ci: requires.ci,
        up_to_date: requires.up_to_date,
        pull_request: requires.pull_request,
        approvals: Box::new([]),
    }
}

#[test]
fn requires_every_wait_where_no_rule_covers_the_branch() {
    let d = domain();
    assert_eq!(d.requires(&adopted(), b"main", Touched::UNKNOWN), ALL);
}

#[test]
fn stock_requires_waits_on_main_and_uncovered_branches_but_not_on_goals() {
    let d = domain();
    let repository = adopted();
    // A goal's branch under the fallback prefix `temper<ID>/` is a goal's branch too
    // (temper/docs/design/domain/forge/adoption.md, 2).
    for (branch, expected) in
        [(b"temper/7/g7".as_slice(), DIRECT), (b"temper42/7/g7", DIRECT), (MAIN, ALL), (b"develop", ALL)]
    {
        assert_eq!(d.requires(&repository, branch, Touched::UNKNOWN), expected, "{branch:?}");
    }
}

#[test]
fn a_pull_request_is_asked_by_any_covering_rule() {
    let mut d = domain();
    let repository = adopted();
    let goal_branch = b"temper/7/g7";
    let rule = settings::LandingRule {
        pattern: GatePattern {
            segments: Box::new([b"branch".as_slice().into(), b"temper".as_slice().into()]),
            last: GateLast::Open(Box::default()),
        },
        ..template(&repository, GateLast::Open(Box::default()), DIRECT)
    };
    standing::keep(&mut d, repository.project, 1, rule.clone());
    assert_eq!(d.requires(&repository, goal_branch, Touched::UNKNOWN), DIRECT);
    assert_eq!(d.requires(&repository, MAIN, Touched::UNKNOWN), ALL);

    standing::keep(&mut d, repository.project, 2, settings::LandingRule { pull_request: true, ..rule });
    assert_eq!(d.requires(&repository, goal_branch, Touched::UNKNOWN), PULL_ONLY);
}

#[test]
fn either_way_wait_also_asks_for_a_pull_request() {
    let mut d = domain();
    let repository = adopted();
    let rule = template(&repository, GateLast::Exact(MAIN.into()), DIRECT);
    standing::keep(&mut d, repository.project, 1, rule);
    let mut row = opening_row();
    for (ci, up_to_date, expected) in [
        (false, false, DIRECT),
        (true, false, Requires { ci: true, ..PULL_ONLY }),
        (false, true, Requires { up_to_date: true, ..PULL_ONLY }),
    ] {
        let mut policy = standing::way::policy();
        policy.landing.ci = ci;
        policy.landing.up_to_date = up_to_date;
        row.way_policy = Some(Box::new(policy));
        assert_eq!(d.change_requires(&row, &repository, Touched::UNKNOWN), expected);
    }
}

#[test]
fn requires_the_union_of_the_covering_rules() {
    let mut d = domain();
    let repository = adopted();
    let ci = template(
        &repository,
        GateLast::Exact(Box::from(b"main".as_slice())),
        Requires { ci: true, up_to_date: false, pull_request: true },
    );
    let up_to_date = template(
        &repository,
        GateLast::Exact(Box::from(b"main".as_slice())),
        Requires { ci: false, up_to_date: true, pull_request: true },
    );
    standing::without_standing_gate(&mut d, repository.project);
    standing::keep(&mut d, 0, 1, ci);
    standing::keep(&mut d, repository.project + 1, 1, up_to_date.clone());
    assert_eq!(
        d.requires(&repository, b"main", Touched::UNKNOWN),
        Requires { ci: true, up_to_date: false, pull_request: true }
    );
    assert_eq!(d.requires(&repository, b"main/child", Touched::UNKNOWN), ALL);

    standing::keep(&mut d, repository.project, 1, up_to_date);
    assert_eq!(d.requires(&repository, b"main", Touched::UNKNOWN), ALL);
}

#[test]
fn requires_a_branch_with_no_name_keeps_the_waits() {
    let mut d = domain();
    let repository = adopted();
    standing::keep(&mut d, repository.project, 1, template(&repository, GateLast::Open(Box::new([])), PULL_ONLY));
    assert_eq!(d.requires(&repository, b"a/b", Touched::UNKNOWN), PULL_ONLY);
    for branch in [b"a//b".as_slice(), b"", b"/a", b"a/"] {
        assert_eq!(d.requires(&repository, branch, Touched::UNKNOWN), ALL);
    }
}
