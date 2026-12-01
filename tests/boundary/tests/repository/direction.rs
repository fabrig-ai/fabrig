//! The trees' dependencies point one way (AGENTS.md, 1): skein names none
//! of smith, jig, temper or hearth, smith names neither jig nor temper, jig
//! never names temper, and hearth names skein alone. Nothing names hearth.
//! Only packages under temper/bin/ may name temper-version in any dependency
//! table (temper/docs/design/release.md, 3).
//! The check reads the workspace's manifests: the members the root
//! `Cargo.toml` lists, and each member's package name and
//! every dependency table (normal, target, dev and build), an inherited
//! entry through the root's `[workspace.dependencies]`, a renamed one by its
//! package. A line it does not read is a failure, never a skip.

use std::path::Path;

use fabrig_boundary::direction::{
    Member, PACKAGE_DIRECTORIES, TREES, breaches, package_breaches, read, step_dependency_breaches, tree,
};

use crate::support::snapshot;

fn workspace() -> Vec<Member> {
    let tree = snapshot();
    let source = tree.text(Path::new("Cargo.toml")).expect("the root manifest is readable");
    let manifest = |directory: &str| {
        tree.text(&Path::new(directory).join("Cargo.toml")).map_err(|why| format!("{directory}/Cargo.toml: {why}"))
    };
    match read(source, manifest) {
        Ok(members) => members,
        Err(why) => panic!("the workspace's manifests: {why}"),
    }
}

#[test]
fn the_trees_depend_upstream_only() {
    let members = workspace();
    for (name, allowed) in TREES {
        let upstream = members
            .iter()
            .filter(|member| tree(&member.directory).is_some_and(|(own, _)| own == name))
            .flat_map(|member| &member.dependencies)
            .filter(|dependency| {
                members.iter().any(|other| {
                    other.name == **dependency
                        && tree(&other.directory).is_some_and(|(theirs, _)| allowed.contains(&theirs))
                })
            })
            .count();
        assert!(allowed.is_empty() || upstream > 0, "the check reads {name}'s dependencies on the trees it may name");
        assert!(
            members.iter().any(|member| tree(&member.directory).is_some_and(|(own, _)| own == name)),
            "the check reads {name}'s members"
        );
    }
    let breaches = breaches(&members);
    assert!(breaches.is_empty(), "dependencies against the trees' direction:\n{}", breaches.join("\n"));
}

#[test]
fn restricted_packages_are_named_only_under_their_directory() {
    let members = workspace();
    for (package, prefix) in PACKAGE_DIRECTORIES {
        assert!(
            members.iter().any(|member| {
                member.directory.starts_with(prefix)
                    && member.dependencies.iter().any(|dependency| dependency == package)
            }),
            "the check reads a dependent on {package} under {prefix}"
        );
    }
    let breaches = package_breaches(&members);
    assert!(breaches.is_empty(), "dependencies outside their permitted directories:\n{}", breaches.join("\n"));
}

#[test]
fn the_step_links_no_product_crate() {
    let metadata = snapshot().metadata().unwrap_or_else(|why| panic!("{why}"));
    let breaches = step_dependency_breaches(metadata).expect("workspace metadata reads");
    assert!(breaches.is_empty(), "{}", breaches.join("\n"));
}
