//! Host tools carry the core's vocabulary and link no agent or application.

use crate::tools::{other_jig_dependency, smith_dependency};
use std::{fs, path::Path};

fn manifest(root: &Path) -> String {
    fs::read_to_string(root.join("jig/crates/jig-protocol-tools/Cargo.toml")).expect("tools manifest is readable")
}

pub fn core_tools_link_no_smith(root: &Path) {
    if let Some(line) = smith_dependency(&manifest(root)) {
        panic!("{line}");
    }
}

pub fn core_tools_link_no_application(root: &Path) {
    if let Some(line) = other_jig_dependency(&manifest(root)) {
        panic!("{line}");
    }
}
