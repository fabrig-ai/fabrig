mod attributes;
mod client_names;
mod graph;
mod kits;
mod test_access;
mod vocabulary;

use crate::manifest::{parse_manifest, walk_directory, workspace_manifest};
use crate::names::{Scan, scan};
use crate::tree::graph::{all_crates, breaches};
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
        "[package]\nname = \"jig-one\"\n[dependencies]\nskein-lib.workspace = true\n".to_owned(),
        "[package]\nname = \"jig-two\"\n[dev-dependencies]\nsample = { workspace = true }\n".to_owned(),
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
