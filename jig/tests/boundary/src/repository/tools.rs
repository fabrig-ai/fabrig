//! Host tools carry the core's vocabulary and link no agent or application.

use super::Inventory;
use crate::tools::{other_jig_dependency, smith_dependency};
use std::path::Path;

fn manifest<'a>(input: &Inventory<'a>) -> &'a str {
    input.files.text(Path::new("jig/crates/jig-protocol-tools/Cargo.toml")).expect("tools manifest is readable")
}

pub fn core_tools_link_no_smith(input: &Inventory<'_>) {
    if let Some(line) = smith_dependency(manifest(input)) {
        panic!("{line}");
    }
}

pub fn core_tools_link_no_application(input: &Inventory<'_>) {
    if let Some(line) = other_jig_dependency(manifest(input)) {
        panic!("{line}");
    }
}
