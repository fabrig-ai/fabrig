mod attributes;
mod client_names;
mod graph;
mod kits;
mod test_access;
mod vocabulary;

use crate::files::Walked;
use crate::manifest::{parse_manifest, walk_directory, workspace_manifest};
use crate::names::{Scan, scan};
use crate::tree::graph::{all_crates, breaches};
use crate::tree::{attributes::source_files as attribute_files, vocabulary::source_parts};
use skein_scratch::Scratch;
use std::fs;
use std::path::{Path, PathBuf};

#[test]
fn workspace_fixture_checks_dependencies_without_a_package() {
    let forbidden = ["tem", "per", "-sample"].concat();
    let manifest =
        format!("[workspace]\nmembers = []\n[workspace.dependencies]\n{forbidden} = {{ path = \"../example\" }}\n");
    let parsed = parse_manifest(PathBuf::from("fixture/Cargo.toml"), &manifest);
    assert_eq!(parsed.name, None);
    assert_eq!(breaches(&[parsed], all_crates), [format!("fixture/Cargo.toml: {forbidden}")]);
    assert!(!workspace_manifest("[workspace]\n[package]\nname = \"jig-sample\"\n"));
}

#[test]
fn the_workspace_share_holds_the_inherited_entries_by_package() {
    let forbidden = ["tem", "per", "-sample"].concat();
    let workspace = format!(
        "[workspace]\nmembers = []\n[workspace.dependencies]\nskein-lib = {{ path = \"skein/crates/skein-lib\" }}\n\
         sample = {{ package = \"{forbidden}\", path = \"sample\" }}\nunused = {{ path = \"unused\" }}\n\
         [profile.dev]\nsample = 1\n"
    );
    let kit = [
        "[package]\nname = \"jig-one\"\n[dependencies]\nskein-lib.workspace = true\n",
        "[package]\nname = \"jig-two\"\n[dev-dependencies]\nsample = { workspace = true }\n",
    ];
    let share = crate::manifest::share(&workspace, &kit);
    assert_eq!(
        share,
        format!(
            "[workspace]\n[workspace.dependencies]\nskein-lib = {{ path = \"skein/crates/skein-lib\" }}\n\
             sample = {{ package = \"{forbidden}\", path = \"sample\" }}\n"
        )
    );
    let parsed = parse_manifest(PathBuf::from("fixture/Cargo.toml"), &share);
    assert_eq!(parsed.dependencies, ["skein-lib", forbidden.as_str()]);
    assert_eq!(breaches(&[parsed], all_crates), [format!("fixture/Cargo.toml: {forbidden}")]);
}

#[test]
fn walk_fixture_skips_build_and_hidden_directories() {
    for (name, at_root, expected) in [
        ("target", true, false),
        (&[".", "g", "it"].concat(), true, false),
        (".config", false, false),
        ("tests", true, true),
        ("target", false, true),
        ("golden", true, false),
        ("golden", false, false),
        ("target-x", true, false),
        ("target-x", false, true),
        ("targets", false, true),
    ] {
        assert_eq!(walk_directory(name, at_root), expected, "{name}, at_root {at_root}");
    }
}

#[test]
fn listed_and_walked_inputs_select_the_same_files() {
    let scratch = Scratch::new("jig-file-selection");
    let root = scratch.path();
    // Manifest, vocabulary, and attribute selections differ at their exclusions.
    let rows = [
        ("jig/crates/sample/Cargo.toml", true, true, false),
        ("jig/crates/sample/src/lib.rs", false, true, true),
        ("jig/crates/sample/src/generated/part.rs", false, false, false),
        ("jig/crates/sample/generated/part.rs", false, true, false),
        ("jig/crates/sample/schema/sample.schema", false, true, false),
        ("jig/crates/sample/elsewhere/sample.schema", false, false, false),
        ("jig/crates/sample/schema/nested/sample.schema", false, false, false),
        ("jig/.hidden/Cargo.toml", false, false, false),
        ("jig/crates/sample/.hidden/part.rs", false, false, true),
        ("jig/crates/sample/golden/part.rs", false, false, true),
        ("jig/target/Cargo.toml", false, false, false),
        ("jig/target/part.rs", false, false, false),
        ("jig/target-copy/part.rs", false, false, true),
        ("jig/crates/sample/target/part.rs", false, true, false),
        ("jigsaw/Cargo.toml", false, false, false),
        ("jigsaw/src/lib.rs", false, false, false),
    ];
    for (path, _, _, _) in rows {
        let path = root.join(path);
        fs::create_dir_all(path.parent().expect("fixture file has a parent")).expect("fixture directory is created");
        fs::write(&path, "[package]\nname = \"sample\"\n").expect("fixture file is written");
    }
    let mut list: Vec<_> = rows.iter().map(|(path, _, _, _)| (*path).to_owned()).collect();
    list.sort_unstable();
    let walked = Walked::new(root);
    for files in [&walked.files(), &walked.with_paths(&list)] {
        let manifests = crate::manifest::manifests(files, Path::new("jig"));
        let parts = source_parts(files);
        let attributes = attribute_files(files);
        for (path, manifest, source, attribute) in rows {
            assert_eq!(manifests.iter().any(|entry| entry.path == root.join(path)), manifest, "manifest {path}");
            assert_eq!(parts.iter().flatten().any(|entry| entry.path == Path::new(path)), source, "vocabulary {path}");
            assert_eq!(attributes.contains(&Path::new(path)), attribute, "attribute {path}");
        }
        assert_eq!(manifests.len(), rows.iter().filter(|row| row.1).count());
        assert_eq!(parts.iter().flatten().count(), rows.iter().filter(|row| row.2).count());
        assert_eq!(attributes.len(), rows.iter().filter(|row| row.3).count());
    }
}

#[test]
fn unqualified_ip_variant_names_stay_refused() {
    let cases: [(&str, &[&str]); 6] = [
        ("core::net::IpAddr::V4", &[]),
        ("core::net::IpAddr::V6", &[]),
        ("V4", &["fixture/address.rs:1: identifier V4"]),
        ("V6", &["fixture/address.rs:1: identifier V6"]),
        ("jig::V4", &["fixture/address.rs:1: identifier V4"]),
        ("customcore::net::IpAddr::V4", &["fixture/address.rs:1: identifier V4"]),
    ];
    for (source, expected) in cases {
        assert_eq!(scan(Path::new("fixture/address.rs"), source, &[], Scan::Names), expected, "{source}");
    }
}
