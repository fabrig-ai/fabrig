//! Compare GitHub's fact list with its conformance cases (tools/repository-step/design.md, 3).

use super::support;
use fabrig_boundary::github::check_fact_names;
use std::path::Path;

#[test]
fn github_conformance_names_every_listed_fact() {
    let snapshot = support::snapshot();
    let list = snapshot.text(Path::new("skein/tests/forge/github/fact-names.txt")).expect("read GitHub fact list");
    let source = snapshot.text(Path::new("skein/tests/forge/github/src/cases.rs")).expect("read GitHub cases.rs");
    check_fact_names(list, source).expect("GitHub conformance names every listed fact once");
}
