//! The repository step's reads check (tools/repository-step/design.md, 4).

use std::{collections::BTreeSet, fs, path::Path, process::Command};

use fabrig_boundary::{
    packages,
    reads::{COUNTS_FILE, findings},
};

fn output(root: &Path, program: &str, args: &[&str]) -> String {
    let output = Command::new(program).args(args).current_dir(root).output().expect("repository command starts");
    assert!(
        output.status.success(),
        "{program} {args:?}: {}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("repository command output is UTF-8")
}

#[test]
fn each_package_reads_outside_as_recorded() {
    let root = skein_scratch::paths::workspace();
    let metadata = output(&root, "cargo", &["metadata", "--no-deps", "--format-version", "1", "--locked"]);
    let tracked = output(&root, "git", &["ls-files", "-z"]);
    let tracked: BTreeSet<_> = tracked.split_terminator('\0').collect();
    let members = packages(&metadata).expect("workspace members read");
    let recorded = fs::read_to_string(root.join(COUNTS_FILE)).expect("outside reads counts file reads");
    let failures = findings(&root, &members, &tracked, &recorded).expect("outside reads scan");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
