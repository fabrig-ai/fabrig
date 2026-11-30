//! The GitHub fact-name rule over small document and source texts.

use fabrig_boundary::github::check_fact_names;

const DOC: &str = "
## 12. Earlier section
`not-a-fact`
## 13. Facts
`pull-settles`, `unchecked`, `owner`, `GET /pull-by-name`
## 14. Verification
`also-not-a-fact`
";
const SOURCE: &str = r#"
const NOTE: &str = "not-a-case";
pub const NAMES: &[&str] = &[
    "pull-settles",
    "installation-repository-removal-refusals",
];
"#;

#[test]
fn the_section_and_case_array_agree() {
    check_fact_names(DOC, SOURCE).expect("the cases cover section 13 once each");
}

#[test]
fn a_fact_without_a_case_names_the_missing_case() {
    let doc = DOC.replace("`pull-settles`", "`pull-settles`, `queue-drains`");
    let error = check_fact_names(&doc, SOURCE).expect_err("a fact has no case");
    assert!(error.contains(r#"facts missing from NAMES: {"queue-drains"}"#), "{error}");
}

#[test]
fn a_case_without_a_fact_names_the_missing_fact() {
    let source = SOURCE.replace(r#""pull-settles","#, r#""pull-settles", "queue-drains","#);
    let error = check_fact_names(DOC, &source).expect_err("a case has no fact");
    assert!(error.contains(r#"names missing from section 13: {"queue-drains"}"#), "{error}");
}

#[test]
fn a_duplicate_case_names_the_repeated_entry() {
    let source = SOURCE.replace(r#""pull-settles","#, r#""pull-settles", "pull-settles","#);
    let error = check_fact_names(DOC, &source).expect_err("a case is named twice");
    assert!(error.contains(r#"duplicate NAMES entries: {"pull-settles"}"#), "{error}");
}
