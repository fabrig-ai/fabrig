//! Kit independence (jig/docs/design/rails.md, 1.6).

use crate::manifest::workspace::{Package, jig_packages};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::Path,
};

// Kits by design, whatever their names say (jig/docs/design/domain/testing-fakes.md, 1).
const WORLD_KITS: [&str; 2] = ["skein-world", "smith-agent-process-world"];

pub(crate) fn world_breaches(packages: &[Package]) -> Vec<String> {
    packages
        .iter()
        .flat_map(|package| {
            package
                .dependencies
                .iter()
                .filter(|name| name.ends_with("-world") && !WORLD_KITS.contains(&name.as_str()))
                .map(|name| format!("{} -> {name}", package.name))
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn return_path(packages: &[Package], start: &str, target: &str) -> Option<Vec<String>> {
    let by_name: BTreeMap<_, _> = packages.iter().map(|package| (package.name.as_str(), package)).collect();
    let mut queue = VecDeque::from([start]);
    let mut parents: BTreeMap<&str, Option<&str>> = BTreeMap::from([(start, None)]);
    while let Some(name) = queue.pop_front() {
        if name == target {
            let mut path = vec![name.to_owned()];
            let mut previous = parents[name];
            while let Some(parent) = previous {
                path.push(parent.to_owned());
                previous = parents[parent];
            }
            path.reverse();
            return Some(path);
        }
        if let Some(package) = by_name.get(name) {
            for dependency in &package.dependencies {
                if !parents.contains_key(dependency.as_str()) {
                    parents.insert(dependency.as_str(), Some(name));
                    queue.push_back(dependency.as_str());
                }
            }
        }
    }
    None
}

pub(crate) fn dev_cycles(packages: &[Package]) -> Vec<String> {
    let mut cycles = BTreeSet::new();
    for package in packages {
        for dependency in &package.dev_dependencies {
            if let Some(path) = return_path(packages, dependency, &package.name) {
                cycles.insert(format!("{} -> dev -> {}", package.name, path.join(" -> ")));
            }
        }
    }
    cycles.into_iter().collect()
}

const DROP_IN_KITS: [&str; 3] = ["jig-conformance", "jig-fake-parties", "jig-fake-workers"];

pub(crate) fn drop_in_breaches(packages: &[Package]) -> Vec<String> {
    packages
        .iter()
        .filter(|package| DROP_IN_KITS.contains(&package.name.as_str()))
        .flat_map(|package| {
            package
                .dependencies
                .iter()
                .filter(|name| name.starts_with("jig-test-"))
                .map(|dependency| format!("{} -> {dependency}", package.name))
        })
        .collect()
}

pub fn kit_packages_depend_on_no_world_except_world_kits(root: &Path) {
    let packages = jig_packages(&root.join("jig"));
    assert!(!packages.is_empty(), "metadata includes jig packages");
    let failures = world_breaches(&packages);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub fn kit_packages_have_no_dev_dependency_cycles(root: &Path) {
    let cycles = dev_cycles(&jig_packages(&root.join("jig")));
    assert!(cycles.is_empty(), "{}", cycles.join("\n"));
}

pub fn drop_in_kits_link_no_test_application_package(root: &Path) {
    let packages = jig_packages(&root.join("jig"));
    for name in DROP_IN_KITS {
        assert_eq!(packages.iter().filter(|package| package.name == name).count(), 1, "one {name} package");
    }
    let failures = drop_in_breaches(&packages);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
