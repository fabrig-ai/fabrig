//! The release switch check on a fixture repository (temper/docs/design/client/root.md, 1.1).

use std::fs;

use fabrig_boundary::{client_releases::findings, snapshot::Snapshot};
use skein_scratch::Scratch;

#[test]
fn unlisted_switch_callers_are_reported_with_their_lines() {
    let scratch = Scratch::new("client-releases");
    let files = [
        ("allowed.rs", "impl Domain { fn release_for_tests(&mut self, flags: Unreleased) {} }"),
        ("comment.rs", "// root.release_for_tests(flags);\nconst NAME: &str = \"release_for_tests\";"),
        ("method.rs", "fn enable(root: &mut Domain) {\n    root.\n        release_for_tests(flags);\n}"),
        ("qualified.rs", "fn enable(root: &mut Domain) {\n    Domain::release_for_tests(root, flags);\n}"),
    ];
    for (path, text) in files {
        fs::write(scratch.path().join(path), text).expect("fixture source");
    }
    let snapshot = Snapshot::walked(scratch.path()).expect("list fixture sources");
    assert_eq!(
        findings(&snapshot, "allowed.rs\n"),
        [
            "method.rs:3: only listed files may name release_for_tests",
            "qualified.rs:2: only listed files may name release_for_tests",
        ]
    );
}
