//! Versioned codec names must be backed by schemas.

use super::Inventory;
use crate::names::{Scan, scan};
use std::path::Path;

pub fn versioned_codec_names_require_a_schema(input: &Inventory<'_>) {
    let path = Path::new("fixture/codecs.rs");
    let source = "use crate::{public_v1, client_v44, cursor_v2, unknown_v1, public_v2, client_v45, cursor_v3};";
    assert_eq!(
        scan(path, source, &[], Scan::KitNames(input.schemas())),
        [
            "fixture/codecs.rs:1: identifier unknown_v1",
            "fixture/codecs.rs:1: identifier public_v2",
            "fixture/codecs.rs:1: identifier client_v45",
            "fixture/codecs.rs:1: identifier cursor_v3",
        ]
    );
}

pub fn kept_codec_names_require_a_retained_schema(input: &Inventory<'_>) {
    let path = Path::new("fixture/codecs.rs");
    let source = "use crate::{people_v17, people_v16, people_v0, unknown_v16};";
    assert_eq!(
        scan(path, source, &[], Scan::KitNames(input.schemas())),
        [
            "fixture/codecs.rs:1: identifier people_v16",
            "fixture/codecs.rs:1: identifier people_v0",
            "fixture/codecs.rs:1: identifier unknown_v16",
        ]
    );
}
