//! The GitHub fact-name rule over small fact lists and source texts.

use fabrig_boundary::github::check_fact_names;

const LIST: &str = "
# A comment names no fact: not-a-fact
pull-settles

  # An indented comment: also-not-a-fact
  installation-repository-removal-refusals
";
const SOURCE: &str = r#"
const NOTE: &str = "not-a-case";
pub const NAMES: &[&str] = &[
    "pull-settles",
    "installation-repository-removal-refusals",
];
"#;

#[test]
fn the_list_and_case_array_agree() {
    check_fact_names(LIST, SOURCE).expect("the cases cover the fact list once each");
}

#[test]
fn a_fact_without_a_case_names_the_missing_case() {
    let list = LIST.replace("pull-settles\n", "pull-settles\nqueue-drains\n");
    let error = check_fact_names(&list, SOURCE).expect_err("a fact has no case");
    assert!(error.contains(r#"facts missing from NAMES: {"queue-drains"}"#), "{error}");
}

#[test]
fn a_case_without_a_fact_names_the_missing_fact() {
    let source = SOURCE.replace(r#""pull-settles","#, r#""pull-settles", "queue-drains","#);
    let error = check_fact_names(LIST, &source).expect_err("a case has no fact");
    assert!(error.contains(r#"names missing from the fact list: {"queue-drains"}"#), "{error}");
}

#[test]
fn a_duplicate_case_names_the_repeated_entry() {
    let source = SOURCE.replace(r#""pull-settles","#, r#""pull-settles", "pull-settles","#);
    let error = check_fact_names(LIST, &source).expect_err("a case is named twice");
    assert!(error.contains(r#"duplicate NAMES entries: {"pull-settles"}"#), "{error}");
}

#[test]
fn a_duplicate_fact_names_the_repeated_entry() {
    let list = LIST.replace("pull-settles\n", "pull-settles\npull-settles\n");
    let error = check_fact_names(&list, SOURCE).expect_err("a fact is listed twice");
    assert!(error.contains(r#"duplicate fact list entries: {"pull-settles"}"#), "{error}");
}

#[test]
fn a_line_of_two_names_is_refused() {
    let list = LIST.replace("pull-settles\n", "pull-settles queue-drains\n");
    let error = check_fact_names(&list, SOURCE).expect_err("a line holds two names");
    assert!(error.contains("a line holds more than one name"), "{error}");
}
