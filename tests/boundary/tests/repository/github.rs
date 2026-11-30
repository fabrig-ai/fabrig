//! Compare GitHub's documented facts with its conformance cases (tools/repository-step/design.md, 3).

use fabrig_boundary::github::check_fact_names;
use skein_scratch::paths;
use std::fs;

#[test]
fn github_conformance_names_every_fact_of_forge_github_13() {
    let root = paths::workspace();
    let doc = fs::read_to_string(root.join("skein/docs/design/forge/github.md")).expect("read GitHub design");
    let source = fs::read_to_string(root.join("skein/tests/forge/github/src/cases.rs")).expect("read GitHub cases.rs");
    check_fact_names(&doc, &source).expect("GitHub conformance names every fact of section 13 once");
}
