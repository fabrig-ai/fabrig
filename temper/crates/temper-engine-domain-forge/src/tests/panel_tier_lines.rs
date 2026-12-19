//! What a red landing's page says its tier found: the run, and the tests that run blames on the landing.
#![expect(clippy::disallowed_types, clippy::disallowed_methods, reason = "ordinary expectations compose test rows")]
use super::*;
use jig_domain_people::ApplicationScope;
use temper_engine_domain_forge_change as change;
use temper_engine_domain_forge_tiers::{Blame, Failures};

fn red_page(blame: Blame) -> Box<[Box<[u8]>]> {
    let merge = fixtures::BASE;
    let mut row = fixtures::opening_row();
    row.change.state = change::State::Red { merge, since: env().wall };
    let mut d = domain();
    outputs(&mut d, Event::Restore { record: Stored::Repository(adopted()) });
    outputs(&mut d, Event::Restore { record: Stored::Change(Box::new(row)) });
    let verification = Verification {
        repository: REPO,
        commit: merge,
        changes: Box::new([fixtures::CHANGE]),
        tiers: Box::new([TierVerification {
            tier: Box::from(b"slow".as_slice()),
            verdict: Some(TierVerdict { run: 2, blame }),
            repaired: None,
        }]),
    };
    d.verifications.insert((REPO, merge), verification).expect("verification room");
    let page = d.panel(fixtures::CHANGE, ApplicationScope::Project(5), env().wall, &LIMITS).expect("known change");
    let PanelStep::Red { tiers, .. } = page.step else { panic!("red panel") };
    tiers
}

fn failures(ids: &[&[u8]]) -> Failures {
    Failures::Tests(ids.iter().map(|id| Box::from(*id)).collect())
}

#[test]
fn a_red_pages_tier_line_names_the_run_and_what_it_blames_on_the_landing() {
    let full = [b'x'; 256];
    let rows: Vec<(&str, Blame, Vec<&[u8]>)> = vec![
        ("one test it owns", Blame::Owns(failures(&[b"no-break"])), vec![b"slow run 2 \xc2\xb7 owns 1 test: no-break"]),
        (
            "two tests it owns, in the order the verdict keeps them",
            Blame::Owns(failures(&[b"suite.alpha", b"suite.beta"])),
            vec![b"slow run 2 \xc2\xb7 owns 2 tests: suite.alpha, suite.beta"],
        ),
        ("failures too many to name", Blame::Owns(Failures::Many), vec![b"slow run 2 \xc2\xb7 owns many tests"]),
        (
            "tests the landing is only suspected of",
            Blame::Suspect(failures(&[b"x", b"y"])),
            vec![b"slow run 2 \xc2\xb7 suspected of 2 tests: x, y"],
        ),
        (
            "many failures it is only suspected of",
            Blame::Suspect(Failures::Many),
            vec![b"slow run 2 \xc2\xb7 suspected of many tests"],
        ),
        ("a test id of full length is kept whole", Blame::Owns(failures(&[&full])), vec![]),
    ];
    for (case, blame, expected) in rows {
        let lines = red_page(blame);
        if expected.is_empty() {
            let [line] = lines.as_ref() else { panic!("{case}: one line") };
            assert!(line.starts_with(b"slow run 2 \xc2\xb7 owns 1 test: ") && line.ends_with(&full), "{case}");
        } else {
            assert_eq!(
                lines.as_ref(),
                expected.iter().map(|line| Box::<[u8]>::from(*line)).collect::<Vec<_>>(),
                "{case}"
            );
        }
    }
    assert_eq!(
        red_page(Blame::Cleared).as_ref(),
        [Box::<[u8]>::from(b"slow run 2".as_slice())],
        "a tier that blames nothing names only its run"
    );
}
