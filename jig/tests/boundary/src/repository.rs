//! Tree checks that run over the supplied files.

pub mod accounts;
pub mod attributes;
pub mod graph;
pub mod kits;
pub mod names;
pub mod test_access;
pub mod tools;
pub mod vocabulary;

use crate::{
    Files,
    manifest::{
        CrateManifest, parse_manifest,
        workspace::{Package, read_manifest},
    },
    names::SchemaNames,
};
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};
use toml::Table;

/// The files and the indexes shared by the kit's checks. Each index is built on demand.
pub struct Inventory<'a> {
    files: Files<'a>,
    kit_manifests: OnceLock<Vec<CrateManifest>>,
    graph_manifests: OnceLock<Vec<CrateManifest>>,
    share: OnceLock<(PathBuf, String)>,
    workspace: OnceLock<Table>,
    packages: OnceLock<Vec<Package>>,
    sources: OnceLock<vocabulary::SourceParts<'a>>,
    schemas: OnceLock<SchemaNames<'a>>,
    words: Vec<String>,
}

impl<'a> Inventory<'a> {
    /// Prepare the kit's checks over these files.
    #[must_use]
    pub fn new(files: Files<'a>) -> Self {
        Self {
            files,
            kit_manifests: OnceLock::new(),
            graph_manifests: OnceLock::new(),
            share: OnceLock::new(),
            workspace: OnceLock::new(),
            packages: OnceLock::new(),
            sources: OnceLock::new(),
            schemas: OnceLock::new(),
            words: vocabulary::forbidden_words(),
        }
    }

    fn kit_manifests(&self) -> &[CrateManifest] {
        self.kit_manifests.get_or_init(|| crate::manifest::manifests(&self.files, Path::new("jig")))
    }

    /// The kit's manifests and its inherited entries, which have no package name.
    fn manifests(&self) -> &[CrateManifest] {
        self.graph_manifests.get_or_init(|| {
            let mut manifests = self.kit_manifests().to_vec();
            let (path, share) = self.workspace_share();
            manifests.push(parse_manifest(path.clone(), share));
            manifests
        })
    }

    fn workspace_share(&self) -> &(PathBuf, String) {
        self.share.get_or_init(|| crate::manifest::workspace_share(&self.files, Path::new("jig")))
    }

    fn workspace(&self) -> &Table {
        self.workspace.get_or_init(|| read_manifest(&self.files, Path::new("Cargo.toml")))
    }

    fn packages(&self) -> &[Package] {
        self.packages.get_or_init(|| crate::manifest::workspace::jig_packages(&self.files, self.workspace()))
    }

    pub(crate) fn source_parts(&self) -> &vocabulary::SourceParts<'a> {
        self.sources.get_or_init(|| vocabulary::source_parts(&self.files))
    }

    fn schemas(&self) -> &SchemaNames<'a> {
        self.schemas.get_or_init(|| SchemaNames::new(&self.files, Path::new("jig")))
    }
}

pub fn the_kit_inherits_from_the_workspace_manifest_above_it(input: &Inventory<'_>) {
    let (path, share) = input.workspace_share();
    assert_eq!(path, &input.files.root().join("Cargo.toml"));
    assert!(share.lines().any(|line| line.starts_with("skein-lib =")), "the kit inherits skein-lib: {share}");
}

pub fn the_store_codecs_world_is_among_the_workspace_worlds(input: &Inventory<'_>) {
    let worlds: Vec<_> =
        input.manifests().iter().filter(|m| m.name.as_deref() == Some("jig-store-codecs-world")).collect();
    assert_eq!(worlds.len(), 1, "one store codecs world");
    let manifest = &worlds[0];
    assert!(manifest.dependencies.iter().all(|name| {
        ["jig-protocol-store", "jig-test-store", "skein-codegen", "skein-lib", "skein-heap"].contains(&name.as_str())
    }));
}

pub fn store_schema_module_names_pass_the_source_guard(input: &Inventory<'_>) {
    let source = "use crate::component_v3 as wire; use crate::notes_v1 as wire;";
    let failures =
        crate::names::scan(Path::new("fixture/codec.rs"), source, &[], crate::names::Scan::KitNames(input.schemas()));
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub fn client_link_depends_only_on_client_vocabulary_and_foundation(input: &Inventory<'_>) {
    let link = input
        .manifests()
        .iter()
        .find(|m| m.name.as_deref() == Some("jig-client-protocol-link"))
        .expect("link manifest");
    assert!(link.dependencies.iter().all(|name| {
        ["skein-lib", "skein-codec", "jig-client-domain", "jig-client-protocol-wire"].contains(&name.as_str())
            || name == "jig-protocol-transcript"
    }));
}

pub fn the_test_store_links_only_its_codec_boundary_and_foundation(input: &Inventory<'_>) {
    let store = input.manifests().iter().find(|m| m.name.as_deref() == Some("jig-test-store")).expect("store manifest");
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
    let source = input.files.text(Path::new("jig/testing/jig-test-store/src/lib.rs")).expect("store source");
    assert!(source.contains("cfg_attr(not(test), no_std)"));
}

pub fn engine_clients_link_only_their_boundary_wire_and_foundation(input: &Inventory<'_>) {
    let selected: Vec<_> = input
        .manifests()
        .iter()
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

pub fn the_store_files_kit_uses_only_the_store_and_foundation(input: &Inventory<'_>) {
    let kit = input
        .manifests()
        .iter()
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
    let source = input
        .files
        .text(kit.path.strip_prefix(input.files.root()).expect("manifest is under the workspace"))
        .expect("store files manifest is readable");
    assert!(source.contains("[lints.clippy]"));
    assert!(input.files.is_file(Path::new("jig/testing/jig-test-store-files/clippy.toml")));
}

pub fn the_native_shell_links_only_the_clients_components_and_foundation(input: &Inventory<'_>) {
    let shell = input
        .manifests()
        .iter()
        .find(|manifest| manifest.name.as_deref() == Some("jig-client-shell-native"))
        .expect("native shell manifest");
    let mut dependencies = shell.dependencies.clone();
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

pub fn engine_http_links_only_its_component_and_foundation(input: &Inventory<'_>) {
    let selected: Vec<_> = input
        .manifests()
        .iter()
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
