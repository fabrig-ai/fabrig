//! Tree checks that run from a supplied workspace root.

pub mod accounts;
pub mod attributes;
pub mod graph;
pub mod kits;
pub mod names;
pub mod test_access;
pub mod tools;
pub mod vocabulary;

use crate::manifest::{CrateManifest, parse_manifest};
use std::{fs, path::Path};

/// The kit's manifests and, as a workspace manifest without a name, the share of the workspace's
/// dependencies that they inherit.
fn manifests(root: &Path) -> Vec<CrateManifest> {
    let kit = root.join("jig");
    let mut manifests = crate::manifest::manifests(&kit);
    let (path, share) = crate::manifest::workspace_share(&kit);
    manifests.push(parse_manifest(path, &share));
    manifests
}

pub fn the_kit_inherits_from_the_workspace_manifest_above_it(root: &Path) {
    let (path, share) = crate::manifest::workspace_share(&root.join("jig"));
    assert_eq!(path, root.join("Cargo.toml"));
    assert!(share.lines().any(|line| line.starts_with("skein-lib =")), "the kit inherits skein-lib: {share}");
}

pub fn the_store_codecs_world_is_among_the_workspace_worlds(root: &Path) {
    let worlds: Vec<_> =
        manifests(root).into_iter().filter(|m| m.name.as_deref() == Some("jig-store-codecs-world")).collect();
    assert_eq!(worlds.len(), 1, "one store codecs world");
    let manifest = &worlds[0];
    assert!(manifest.dependencies.iter().all(|name| {
        ["jig-protocol-store", "jig-test-store", "skein-codegen", "skein-lib", "skein-heap"].contains(&name.as_str())
    }));
}

pub fn store_schema_module_names_pass_the_source_guard(root: &Path) {
    let source = "use crate::component_v3 as wire; use crate::notes_v1 as wire;";
    let failures =
        crate::names::scan(Path::new("fixture/codec.rs"), source, &[], crate::names::Scan::KitNames(&root.join("jig")));
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub fn client_link_depends_only_on_client_vocabulary_and_foundation(root: &Path) {
    let link = manifests(root)
        .into_iter()
        .find(|m| m.name.as_deref() == Some("jig-client-protocol-link"))
        .expect("link manifest");
    assert!(link.dependencies.iter().all(|name| {
        ["skein-lib", "skein-codec", "jig-client-domain", "jig-client-protocol-wire"].contains(&name.as_str())
            || name == "jig-protocol-transcript"
    }));
}

pub fn the_test_store_links_only_its_codec_boundary_and_foundation(root: &Path) {
    let store =
        manifests(root).into_iter().find(|m| m.name.as_deref() == Some("jig-test-store")).expect("store manifest");
    assert!(store.dependencies.iter().all(|name| {
        [
            "jig-test-connector",
            "jig-test-domain",
            "jig-test-store-codec",
            "jig-domain-core",
            "jig-domain-notes",
            "jig-domain-people",
            "jig-protocol-store",
            "jig-protocol-transcript",
            "skein-kv",
            "skein-lib",
            "skein-codec",
        ]
        .contains(&name.as_str())
    }));
    let source = fs::read_to_string(root.join("jig").join("testing/jig-test-store/src/lib.rs")).expect("store source");
    assert!(source.contains("cfg_attr(not(test), no_std)"));
}

pub fn engine_clients_link_only_their_boundary_wire_and_foundation(root: &Path) {
    let selected: Vec<_> = manifests(root)
        .into_iter()
        .filter(|manifest| manifest.name.as_deref() == Some("jig-protocol-engine-clients"))
        .collect();
    assert_eq!(selected.len(), 1, "one engine client component");
    assert!(selected[0].dependencies.iter().all(|name| {
        [
            "jig-client-protocol-wire",
            "jig-domain-accounts",
            "jig-domain-authority",
            "jig-domain-core-vocabulary",
            "jig-domain-fleet",
            "jig-domain-link",
            "jig-domain-notes",
            "jig-domain-people",
            "jig-domain-tasks",
            "jig-domain-views",
            "jig-protocol-engine-clients-codec",
            "jig-protocol-store",
            "jig-protocol-transcript",
            "skein-codec",
            "skein-lib",
            "skein-oauth-issuer",
        ]
        .contains(&name.as_str())
    }));
}

pub fn the_store_files_kit_uses_only_the_store_and_foundation(root: &Path) {
    let kit = manifests(root)
        .into_iter()
        .find(|m| m.name.as_deref() == Some("jig-test-store-files"))
        .expect("store files manifest");
    assert!(kit.dependencies.iter().all(|name| {
        [
            "jig-conformance",
            "jig-test-store",
            "jig-test-domain",
            "jig-test-connector",
            "jig-protocol-store",
            "jig-domain-core",
            "jig-domain-tasks",
            "skein-codec",
            "skein-lib",
            "skein-io",
            "skein-kv",
            "skein-fake-machine",
            "skein-fork",
            "skein-sim",
        ]
        .contains(&name.as_str())
    }));
    let source = fs::read_to_string(kit.path).expect("store files manifest is readable");
    assert!(source.contains("[lints.clippy]"));
    assert!(root.join("jig").join("testing/jig-test-store-files/clippy.toml").is_file());
}

pub fn the_native_shell_links_only_the_clients_components_and_foundation(root: &Path) {
    let shell = manifests(root)
        .into_iter()
        .find(|manifest| manifest.name.as_deref() == Some("jig-client-shell-native"))
        .expect("native shell manifest");
    let mut dependencies = shell.dependencies;
    dependencies.sort();
    assert_eq!(
        dependencies,
        [
            "jig-client",
            "jig-client-protocol-http",
            "jig-client-protocol-wire",
            "skein-http",
            "skein-io",
            "skein-lib",
            "skein-tls"
        ]
    );
}

pub fn engine_http_links_only_its_component_and_foundation(root: &Path) {
    let selected: Vec<_> = manifests(root)
        .into_iter()
        .filter(|manifest| manifest.name.as_deref() == Some("jig-protocol-engine-clients-http"))
        .collect();
    assert_eq!(selected.len(), 1, "one engine HTTP mapping");
    let mut dependencies = selected[0].dependencies.clone();
    dependencies.sort();
    assert_eq!(
        dependencies,
        ["jig-client-protocol-wire", "jig-protocol-engine-clients", "skein-http", "skein-io", "skein-lib"]
    );
}
