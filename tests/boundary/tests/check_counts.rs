//! Only the kits can record checks (`skein/docs/design/testing/checks.md`, 1).

use fabrig_boundary::check_counts::{finding, reference_line};

#[test]
fn direct_and_imported_uses_are_reserved_to_helpers() {
    let path = "tree/tests/suite.rs";
    for source in [
        "#[test] fn story() { skein_checks :: count(\"seed\", 1); }",
        "use ::skein_checks::{count as record}; #[test] fn story() { record(\"seed\", 1); }",
        "extern crate skein_checks as checks; #[test] fn story() { checks::count(\"seed\", 1); }",
    ] {
        let line = reference_line(source).expect("the counter reference is found");
        assert_eq!(
            finding(path, line, source, false).as_deref(),
            Some("tree/tests/suite.rs:1: only listed kit files may use skein_checks")
        );
        assert!(finding(path, line, source, true).is_some(), "a listed file cannot count for its own test");
    }
    let helper = "fn run() { skein_checks::count(\"seed\", 1); }";
    assert_eq!(finding(path, reference_line(helper).expect("the counter reference is found"), helper, true), None);
    assert_eq!(reference_line("// skein_checks::count\nconst EXAMPLE: &str = \"skein_checks\";"), None);
}
