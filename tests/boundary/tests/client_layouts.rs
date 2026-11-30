//! Client versions are frozen (jig/docs/design/protocol/client/versions.md, 1).

use std::collections::BTreeMap;

use fabrig_boundary::client_layouts::{family_text, versions};
use skein_codec::schema;

const BEFORE: &str = "family jig-client-wire 19\n# A client record.\nrecord Value { value: u64 }\n";

#[test]
fn a_field_added_at_the_same_version_passes() {
    let changed = BEFORE.replace("value: u64", "value: u64 added: u32");
    assert_eq!(versions(Some(BEFORE), &changed), None);
}

#[test]
fn a_version_move_is_refused_with_or_without_a_layout_change() {
    let with_field = BEFORE.replace("value: u64", "value: u64 added: u32");
    for (text, current) in [(BEFORE, 20), (&with_field, 18)] {
        let changed = text.replace("wire 19", &format!("wire {current}"));
        let finding = versions(Some(BEFORE), &changed).expect("a version move is refused");
        assert_eq!(
            finding.to_string(),
            format!("jig-client-wire version 19 moved to {current}: client versions are frozen")
        );
    }
}

#[test]
fn a_family_absent_at_the_base_passes() {
    assert_eq!(versions(None, BEFORE), None);
}

#[test]
fn a_comment_change_passes() {
    let changed = BEFORE.replace("A client record.", "Another comment.");
    assert_eq!(versions(Some(BEFORE), &changed), None);
}

#[test]
fn headers_find_families_and_include_their_fragments() {
    let files = BTreeMap::from([
        ("client-v19.schema".into(), BEFORE.into()),
        ("client-v19-part1.schema".into(), "record Tail { value: Value }\n".into()),
        ("public-v1.schema".into(), "family jig-public-wire 1\nrecord Public { value: u8 }\n".into()),
    ]);
    let text = family_text(&files, "jig-client-wire").expect("client found by its header");
    assert!(schema::parse(text.as_bytes()).expect("whole family parses").find(b"Tail").is_some());
    assert!(family_text(&files, "temper-client-wire").is_none());
    assert_eq!(family_text(&files, "jig-public-wire"), files.get("public-v1.schema").cloned());
}
