//! Fixture tests for the outward scan (tools/outward/design.md, 5).

use std::collections::BTreeMap;

use fabrig_boundary::outward::{LIST, OWN, REPOSITORY_OWN, binary, left_out, parse, verdict};

#[test]
fn malformed_lists_name_the_line() {
    for line in [
        "x w name",
        "w x name",
        "w w",
        "w w ",
        "w  w name",
        "w w name ",
        "w w é",
        "w w Name",
        "w w name\r",
        "w w na\tme",
        "# é",
    ] {
        let text = format!("# list\n\n{line}\n");
        let Err(error) = parse(&text) else { panic!("a malformed line must fail") };
        assert_eq!(error, "names.txt:3: malformed entry", "{line:?}");
    }
    assert_eq!(parse("# list\n\nw w name\n").expect("a valid entry").len(), 1);
}

#[test]
fn the_check_leaves_out_plan_directories_and_its_own_file() {
    for (path, expected) in [
        ("temper/docs/plan/outward-rule/inputs/request.md", true),
        ("smith/docs/plan/sign-in-wait/plan.toml", true),
        (OWN, true),
        (REPOSITORY_OWN, true),
        (LIST, true),
        ("temper/docs/plan/a.md", false),
        ("docs/plan/a/b.md", false),
        ("temper/crates/a/docs/plan/b/c.md", false),
        ("temper/docs/planning.md", false),
        ("temper/docs/design/plan/a.md", false),
        ("tests/boundary/tests/direction.rs", false),
    ] {
        assert_eq!(left_out(path), expected, "{path}");
    }
}

#[test]
fn a_nul_in_the_first_8000_bytes_makes_a_file_binary() {
    for (nul, expected) in [(Some(0), true), (Some(7999), true), (Some(8000), false), (None, false)] {
        let mut bytes = vec![b'x'; 8001];
        if let Some(index) = nul {
            bytes[index] = 0;
        }
        assert_eq!(binary(&bytes), expected, "NUL at {nul:?}");
    }
}

#[test]
fn no_name_passes() {
    assert_eq!(verdict(&BTreeMap::new()), Ok(()));
}

#[test]
fn any_name_fails_and_the_failure_lists_each_file_line_and_match() {
    let found = BTreeMap::from([
        ("a.md".to_owned(), vec![(2, "fab".to_owned()), (7, "heavy cargo".to_owned())]),
        ("b.md".to_owned(), vec![(1, "hel8".to_owned())]),
    ]);
    let failure = verdict(&found).expect_err("any name fails");
    for text in ["a.md:2: fab", "a.md:7: heavy cargo", "b.md:1: hel8"] {
        assert!(failure.contains(text), "missing {text:?}: {failure}");
    }
}
