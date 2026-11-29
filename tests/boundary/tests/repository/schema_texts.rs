//! The repository step's `schema_texts` checks (tools/repository-step/design.md, 2).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use fabrig_boundary::schema_texts::{inspect, owners};

#[test]
fn each_current_schema_text_is_embedded_once_by_its_owner() {
    let root = skein_scratch::paths::workspace();
    let list = fs::read_to_string(root.join("tools/merge/codecs.txt")).expect("codec list");
    let owners = owners(&list);
    let output =
        Command::new("git").args(["ls-files", "-z", "--", "*.rs"]).current_dir(&root).output().expect("tracked Rust");
    assert!(output.status.success(), "git ls-files: {}", String::from_utf8_lossy(&output.stderr));
    let mut counts = BTreeMap::<_, usize>::new();
    let mut failures = Vec::new();
    for raw in output.stdout.split(|byte| *byte == 0).filter(|path| !path.is_empty()) {
        let file = Path::new(std::str::from_utf8(raw).expect("UTF-8 tracked path"));
        let source = fs::read_to_string(root.join(file)).expect("tracked Rust source");
        if !source.contains("include_str") || !source.contains(".schema") {
            continue;
        }
        let (seen, refused) = inspect(file, &source, &owners);
        failures.extend(refused);
        for schema in seen {
            *counts.entry(schema).or_default() += 1;
        }
    }
    for schema in owners.keys() {
        let count = counts.get(schema).copied().unwrap_or(0);
        if count != 1 {
            failures.push(format!("{}: expected one owner embed, found {count}", schema.display()));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
