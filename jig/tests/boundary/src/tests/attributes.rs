use crate::tree::attributes::breaches;
use std::path::Path;

#[test]
fn attribute_fixture_reports_inner_and_outer_exceptions() {
    let path = Path::new("fixture/source.rs");
    let source = ["// fixture\n#", "![allow(dead_code)]\n#", "[allow(unused)]\n"].concat();
    assert_eq!(
        breaches(path, &source),
        ["fixture/source.rs:2: lint exception must use expect", "fixture/source.rs:3: lint exception must use expect",]
    );
    assert_eq!(breaches(path, "#![expect(dead_code, reason = \"fixture\")]\n").len(), 0);
}
