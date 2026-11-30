//! Client versions are frozen (jig/docs/design/protocol/client/versions.md, 1).

use std::{collections::BTreeMap, fs, path::Path};

use fabrig_boundary::client_layouts::{family_text, versions};
use fabrig_boundary::formats::{git, history_base};
use skein_scratch::paths;

const FAMILIES: &[(&str, &str)] = &[
    ("jig-client-wire", "jig/crates/jig-client-protocol-wire"),
    ("jig-public-wire", "jig/crates/jig-client-protocol-wire"),
    ("jig-engine-cursor", "jig/crates/jig-protocol-engine-clients-codec"),
    ("jig-client-view-records", "jig/crates/jig-client-view-codec"),
    ("temper-client-wire", "temper/crates/temper-client-protocol-wire"),
    ("temper-public-wire", "temper/crates/temper-client-protocol-wire"),
];

fn current_files(owner: &Path) -> BTreeMap<String, String> {
    fs::read_dir(owner.join("schema"))
        .expect("read client schemas")
        .map(|entry| entry.expect("read schema entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "schema") && path.is_file())
        .map(|path| {
            let name = path.file_name().expect("schema file name").to_str().expect("UTF-8 file name").to_owned();
            (name, fs::read_to_string(path).expect("read schema text"))
        })
        .collect()
}

fn base_files(owner: &Path, base: &str) -> BTreeMap<String, String> {
    let files = git(owner, &["ls-tree", "-r", "--name-only", "-z", base, "--", "schema"]).expect("list base schemas");
    files
        .split(|byte| *byte == 0)
        .filter(|bytes| !bytes.is_empty())
        .map(|bytes| std::str::from_utf8(bytes).expect("UTF-8 git path"))
        .map(Path::new)
        .filter(|path| {
            path.parent() == Some(Path::new("schema")) && path.extension().is_some_and(|ext| ext == "schema")
        })
        .map(|path| {
            let object = format!("{base}:./{}", path.display());
            let text = String::from_utf8(git(owner, &["show", &object]).expect("read base schema"))
                .expect("UTF-8 base schema");
            (path.file_name().expect("schema file name").to_str().expect("UTF-8 file name").to_owned(), text)
        })
        .collect()
}

#[test]
fn client_versions_are_frozen() {
    let root = paths::workspace();
    let base = history_base(&root, false, "client version check");
    let mut failures = Vec::new();
    for &(family, owner) in FAMILIES {
        let owner = root.join(owner);
        let current = family_text(&current_files(&owner), family).expect("current family header exists");
        let before = family_text(&base_files(&owner, &base), family).or_else(|| {
            // The base can hold these schemas in the translation crates.
            let translation = match family {
                "jig-engine-cursor" => "jig/crates/jig-protocol-engine-clients",
                "jig-client-view-records" => "jig/crates/jig-client-view",
                _ => return None,
            };
            family_text(&base_files(&root.join(translation), &base), family)
        });
        if let Some(finding) = versions(before.as_deref(), &current) {
            failures.push(finding.to_string());
        }
    }
    assert!(failures.is_empty(), "base {base}:\n{}", failures.join("\n"));
}
