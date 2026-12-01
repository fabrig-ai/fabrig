//! Kept host-tool contracts, contiguous versions and breaking floors
//! (temper/docs/design/protocol/wires.md, 7 and 11).

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use crate::snapshot::Snapshot;

/// The repository-relative directory of the kept host-tool contracts.
pub const CONTRACT: &str = "temper/crates/temper-engine-smith/contract";

/// Kept host-tool contract texts and floor, keyed by file name.
pub type Files = BTreeMap<String, Vec<u8>>;

#[expect(clippy::case_sensitive_file_extension_comparisons, reason = "kept contract names use the exact .txt suffix")]
fn contract_name(name: &str) -> bool {
    name.starts_with("host-tools-v") && name.ends_with(".txt")
}

/// Whether a file name denotes a contract, breaking note or floor to keep.
#[must_use]
pub fn tracked_name(name: &str) -> bool {
    name == "floor" || contract_name(name) || (name.starts_with("host-tools-v") && name.ends_with(".breaking"))
}

/// Read kept contracts, breaking notes and the floor from the snapshot.
///
/// # Panics
/// Panics if the kept contract directory or a kept text cannot be read.
#[must_use]
pub fn current(snapshot: &Snapshot) -> Files {
    let directory = Path::new(CONTRACT);
    snapshot.check_directory(directory).expect("read kept contract directory");
    let mut files = Files::new();
    for path in snapshot.under(CONTRACT).iter().map(Path::new).filter(|path| path.parent() == Some(directory)) {
        let name = path.file_name().expect("contract filename").to_str().expect("UTF-8 filename");
        if tracked_name(name) {
            files.insert(name.to_owned(), snapshot.bytes(path).expect("read kept text").to_vec());
        }
    }
    files
}

/// Find kept contracts that changed and invalid version or floor moves.
#[must_use]
pub fn check(base: &Files, tree: &Files) -> Vec<String> {
    let mut failures = Vec::new();
    for (name, bytes) in base {
        if contract_name(name) && tree.get(name) != Some(bytes) {
            failures.push(format!("landed contract changed or removed: {name}"));
        }
    }
    let current_version = check_versions(tree, &mut failures);
    if let Ok(current_floor) = floor(tree) {
        check_floor(base, tree, current_version, current_floor, &mut failures);
    }
    failures
}

/// Record invalid current versions and floor, returning the greatest version.
#[must_use]
pub fn check_versions(tree: &Files, failures: &mut Vec<String>) -> u16 {
    let mut versions = BTreeSet::new();
    for name in tree.keys().filter(|name| contract_name(name)) {
        let version = name
            .strip_prefix("host-tools-v")
            .and_then(|tail| tail.strip_suffix(".txt"))
            .and_then(|number| number.parse::<u16>().ok());
        match version {
            Some(number) if number != 0 && *name == format!("host-tools-v{number}.txt") => {
                versions.insert(number);
            }
            Some(_) | None => failures.push(format!("invalid contract version: {name}")),
        }
    }
    let greatest = versions.last().copied().unwrap_or(1);
    for version in 1..=greatest {
        if !versions.contains(&version) {
            failures.push(format!("missing kept contract: host-tools-v{version}.txt"));
        }
    }
    match floor(tree) {
        Err(why) => failures.push(why),
        Ok(floor) if floor > greatest => {
            failures.push(format!("contract/floor {floor} exceeds current version {greatest}"));
        }
        Ok(_) => {}
    }
    greatest
}

fn floor(files: &Files) -> Result<u16, String> {
    let Some(bytes) = files.get("floor") else { return Err("missing contract/floor".to_owned()) };
    let number = std::str::from_utf8(bytes)
        .ok()
        .and_then(|text| text.strip_suffix('\n'))
        .and_then(|text| text.parse::<u16>().ok());
    match number {
        Some(number) if number != 0 && *bytes == format!("{number}\n").as_bytes() => Ok(number),
        Some(_) | None => Err("contract/floor must be one positive decimal line".to_owned()),
    }
}

fn check_floor(base: &Files, tree: &Files, current: u16, current_floor: u16, failures: &mut Vec<String>) {
    // A base predating contract/floor answers from version 1.
    let previous_floor = if base.contains_key("floor") { floor(base).expect("the landed floor is valid") } else { 1 };
    let floor = current_floor;
    if floor < previous_floor {
        failures.push(format!("contract/floor lowered from {previous_floor} to {floor}"));
    }
    let previous = base
        .keys()
        .filter_map(|name| name.strip_prefix("host-tools-v")?.strip_suffix(".txt")?.parse::<u16>().ok())
        .max()
        .unwrap_or(1);
    if current > previous {
        let breaking = format!("host-tools-v{current}.breaking");
        if let Some(reason) = tree.get(&breaking) {
            if std::str::from_utf8(reason).unwrap_or_default().trim().is_empty() {
                failures.push(format!("{breaking} must hold the breaking move's reason"));
            }
            if floor != current {
                failures.push(format!("{breaking} requires contract/floor {current}, not {floor}"));
            }
        } else if floor > previous {
            failures.push(format!("contract/floor {floor} passes previous version {previous}: add {breaking} with the reason, or keep the floor at or below {previous}"));
        }
    }
}
