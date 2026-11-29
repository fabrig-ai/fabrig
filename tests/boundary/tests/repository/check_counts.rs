//! The repository step's `check_counts` checks (tools/repository-step/design.md, 2).

use std::{collections::BTreeSet, fs, process::Command};

use fabrig_boundary::check_counts::{finding, reference_line};

const KIT_FILES: &str = include_str!("../check_counts.txt");

#[test]
fn only_listed_kit_files_use_the_counter() {
    let root = skein_scratch::paths::workspace();
    // Only a file naming the crate can use it, so git's own search picks the candidates: reading every tracked
    // source here instead cost the checks layer some 15e9 instructions (tools/tiers/budgets.md, 8).
    let output = Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["grep", "-l", "-z", "-F", "skein_checks", "--", "*.rs"])
        .output()
        .expect("search tracked Rust sources");
    assert!(
        output.status.success() || output.status.code() == Some(1),
        "git grep: {}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let mut remaining: BTreeSet<_> = KIT_FILES.lines().collect();
    assert_eq!(remaining.len(), KIT_FILES.lines().count(), "each kit file is listed once");
    let mut findings = Vec::new();
    for path in output.stdout.split(|byte| *byte == 0).filter(|path| !path.is_empty()) {
        let path = std::str::from_utf8(path).expect("tracked path is UTF-8");
        let source = fs::read_to_string(root.join(path)).unwrap_or_else(|error| panic!("{path}: {error}"));
        if let Some(line) = reference_line(&source)
            && let Some(finding) = finding(path, line, &source, remaining.remove(path))
        {
            findings.push(finding);
        }
    }
    for path in remaining {
        findings.push(format!("{path}: listed kit file has no counter use"));
    }
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}
