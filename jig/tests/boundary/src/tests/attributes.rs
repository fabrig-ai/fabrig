use crate::tree::attributes::{breaches, byte_breaches};
use std::{io::ErrorKind, path::Path};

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

#[test]
fn attribute_prefilter_matches_the_line_scan() {
    let path = Path::new("fixture/source.rs");
    let cases = [
        (concat!("#", "![allow(dead_code)]\nfn main() {}\n"), 1),
        (concat!("// comment\r\n// #", "[allow(unused)]\r\n"), 1),
        (concat!("const TEXT: &str = r\"before\n#", "![allow(dead_code)]\nafter\";"), 1),
        ("// café\n#[expect(dead_code, reason = \"fixture\")]\n", 0),
        ("fn main() {}\n", 0),
    ];
    for (source, count) in cases {
        let expected = breaches(path, source);
        assert_eq!(expected.len(), count, "{source:?}");
        assert_eq!(byte_breaches(path, source.as_bytes()).expect("source is UTF-8"), expected, "{source:?}");
    }
    let error = byte_breaches(path, b"// \xff").expect_err("non-UTF-8 fails even without an attribute");
    assert_eq!(error.kind(), ErrorKind::InvalidData);
}
