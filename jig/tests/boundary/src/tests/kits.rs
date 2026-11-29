use crate::manifest::workspace::Package;
use crate::tree::kits::{dev_cycles, drop_in_breaches, world_breaches};

fn fixture(name: &str, normal: &[&str], dev: &[&str]) -> Package {
    Package {
        name: name.to_owned(),
        dependencies: normal.iter().chain(dev).map(|name| (*name).to_owned()).collect(),
        dev_dependencies: dev.iter().map(|name| (*name).to_owned()).collect(),
    }
}

#[test]
fn world_edges_name_normal_and_dev_dependencies_except_world_kits() {
    let packages = [fixture("jig-sample", &["normal-world"], &["dev-world"])];
    assert_eq!(world_breaches(&packages), ["jig-sample -> dev-world", "jig-sample -> normal-world"]);
    let packages = [fixture("jig-sample", &["skein-world", "another-world"], &["smith-agent-process-world"])];
    assert_eq!(world_breaches(&packages), ["jig-sample -> another-world"]);
}

#[test]
fn cycles_name_the_dev_edge_and_each_package_on_the_return_path() {
    let packages = [fixture("a", &[], &["b"]), fixture("b", &["c"], &[]), fixture("c", &["a"], &[])];
    assert_eq!(dev_cycles(&packages), ["a -> dev -> b -> c -> a"]);
    let packages = [fixture("a", &[], &["b"]), fixture("b", &[], &["a"])];
    assert_eq!(dev_cycles(&packages), ["a -> dev -> b -> a", "b -> dev -> a -> b"]);
    assert_eq!(dev_cycles(&[fixture("a", &[], &["b"]), fixture("b", &[], &[])]).len(), 0);
    assert_eq!(dev_cycles(&[fixture("a", &[], &["a"])]), ["a -> dev -> a"]);
}

#[test]
fn drop_in_edges_name_each_test_application_dependency() {
    let packages = [
        fixture("jig-conformance", &["jig-test-domain"], &["jig-test-profile"]),
        fixture("jig-fake-parties", &["skein-lib"], &[]),
        fixture("jig-fake-workers", &["jig-test-worker"], &[]),
        fixture("jig-sample", &["jig-test-domain"], &[]),
    ];
    assert_eq!(
        drop_in_breaches(&packages),
        [
            "jig-conformance -> jig-test-domain",
            "jig-conformance -> jig-test-profile",
            "jig-fake-workers -> jig-test-worker",
        ]
    );
}
