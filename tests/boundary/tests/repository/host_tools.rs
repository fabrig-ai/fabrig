//! Kept host-tool contracts, contiguous versions and breaking floors
//! (temper/docs/design/protocol/wires.md, 7 and 11).

use std::path::Path;

use fabrig_boundary::formats::{git, history_base};
use fabrig_boundary::host_tools::{CONTRACT, Files, check, check_versions, current, tracked_name};

use super::support::snapshot;

fn landed(root: &Path, base: &str) -> Files {
    let listed =
        git(root, &["ls-tree", "-r", "--name-only", "-z", base, "--", CONTRACT]).expect("list base's kept contracts");
    let mut files = Files::new();
    for bytes in listed.split(|byte| *byte == 0).filter(|path| !path.is_empty()) {
        let path = std::str::from_utf8(bytes).expect("git path is UTF-8");
        let name = Path::new(path).file_name().expect("contract filename").to_str().expect("UTF-8 filename");
        if tracked_name(name) {
            files
                .insert(name.to_owned(), git(root, &["show", &format!("{base}:{path}")]).expect("read kept base text"));
        }
    }
    files
}

#[test]
fn current_host_tool_contract_versions_and_floor_are_valid() {
    let mut failures = Vec::new();
    let _ = check_versions(&current(snapshot()), &mut failures);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn host_tool_contract_history_is_kept() {
    let snapshot = snapshot();
    let root = snapshot.root();
    let base = history_base(root, true, "host-tool contract");
    let failures = check(&landed(root, &base), &current(snapshot));
    assert!(failures.is_empty(), "base {base}:\n{}", failures.join("\n"));
}
