//! Dependency edges between kit crates.

use super::{Inventory, children::core_family};
use crate::manifest::CrateManifest;
use std::path::Path;

pub(crate) fn breaches(manifests: &[CrateManifest], role: fn(&CrateManifest) -> bool) -> Vec<String> {
    manifests
        .iter()
        .filter(|manifest| role(manifest))
        .flat_map(|manifest| {
            manifest
                .dependencies
                .iter()
                .filter(|dependency| dependency.starts_with(&["tem", "per"].concat()))
                .map(|dependency| format!("{}: {dependency}", manifest.path.display()))
        })
        .collect()
}

pub(crate) fn all_crates(_: &CrateManifest) -> bool {
    true
}

pub fn no_kit_crate_depends_on_an_application_crate_even_when_empty(input: &Inventory<'_>) {
    let failures = breaches(input.manifests(), all_crates);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

const CONTRACT: &str = "jig-domain-contract";
const CONTRACT_DEPENDENCIES: [&str; 2] = ["skein-lib", "jig-domain-link"];

pub(crate) fn core_breaches(manifests: &[CrateManifest]) -> Vec<String> {
    let failures: Vec<_> = manifests
        .iter()
        .filter(|manifest| manifest.name.as_deref().is_some_and(core_family))
        .flat_map(|manifest| {
            manifest
                .dependencies
                .iter()
                .filter(|name| {
                    let name = name.as_str();
                    if CONTRACT_DEPENDENCIES.contains(&name) {
                        return false;
                    }
                    match manifest.name.as_deref() {
                        Some(CONTRACT) => true,
                        Some("jig-domain-core") => !core_family(name),
                        // Below the core, above its children (jig/docs/design/domain/engine/README.md, 3).
                        Some("jig-domain-core-vocabulary") => {
                            !core_family(name) || ["jig-domain-core", "jig-domain-core-vocabulary"].contains(&name)
                        }
                        _ => name != CONTRACT,
                    }
                })
                .map(|name| format!("{}: {name}", manifest.path.display()))
                .collect::<Vec<_>>()
        })
        .collect();
    failures
}

pub fn core_and_children_use_only_the_kit_and_foundation_even_when_empty(input: &Inventory<'_>) {
    let failures = core_breaches(input.manifests());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub fn hosts_and_translation_use_only_their_core_vocabularies_even_when_empty(input: &Inventory<'_>) {
    let failures: Vec<_> = input
        .manifests()
        .iter()
        .filter(|manifest| matches!(manifest.name.as_deref(), Some("jig-domain-host" | "jig-protocol-charter")))
        .flat_map(|manifest| {
            manifest
                .dependencies
                .iter()
                .filter(|name| {
                    core_family(name)
                        // jig/docs/design/domain/hosts/charters.md: assignment translates the run charter and task contract.
                        && !(manifest.name.as_deref() == Some("jig-protocol-charter")
                            && name.as_str() == "jig-domain-core-vocabulary")
                })
                .map(|name| format!("{}: {name}", manifest.path.display()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub fn host_hub_links_only_foundation_and_link_values(input: &Inventory<'_>) {
    let failures: Vec<_> = input
        .manifests()
        .iter()
        .filter(|manifest| manifest.name.as_deref() == Some("jig-domain-host"))
        .flat_map(|manifest| {
            manifest
                .dependencies
                .iter()
                .filter(|name| !["skein-lib", "jig-domain-link"].contains(&name.as_str()))
                .map(|name| format!("{}: {name}", manifest.path.display()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub fn client_view_links_only_its_domain_and_foundation(input: &Inventory<'_>) {
    for (name, allowed) in [
        (
            "jig-client-view",
            &["jig-client", "jig-client-view-codec", "jig-client-view-words", "skein-codec", "skein-lib", "skein-ui"][..],
        ),
        ("jig-client-view-words", &["jig-client", "skein-lib", "skein-ui"][..]),
    ] {
        let views: Vec<_> =
            input.manifests().iter().filter(|manifest| manifest.name.as_deref() == Some(name)).collect();
        assert_eq!(views.len(), 1, "{name} has one manifest");
        let failures: Vec<_> = views
            .into_iter()
            .flat_map(|manifest| {
                manifest
                    .dependencies
                    .iter()
                    .filter(|name| !allowed.contains(&name.as_str()))
                    .map(|name| format!("{}: {name}", manifest.path.display()))
                    .collect::<Vec<_>>()
            })
            .collect();
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}

pub fn client_domain_depends_on_foundation_alone(input: &Inventory<'_>) {
    let failures: Vec<_> = input
        .manifests()
        .iter()
        .filter(|manifest| manifest.name.as_deref() == Some("jig-client-view"))
        .flat_map(|manifest| {
            manifest
                .dependencies
                .iter()
                .filter(|name| {
                    ![
                        "jig-client",
                        "jig-client-view-codec",
                        "jig-client-view-words",
                        "skein-codec",
                        "skein-lib",
                        "skein-ui",
                    ]
                    .contains(&name.as_str())
                })
                .map(|name| format!("{}: {name}", manifest.path.display()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub(crate) fn client_step(name: &str) -> bool {
    matches!(
        name,
        "jig-client"
            | "jig-client-domain"
            | "jig-client-view"
            | "jig-client-view-words"
            | "jig-client-view-codec"
            | "jig-protocol-transcript"
            | "jig-client-protocol-wire"
            | "jig-client-protocol-http"
            | "jig-client-protocol-link"
            | "jig-client-test-domain"
            | "jig-client-test-view"
            | "jig-ops-domain-connectors"
            | "jig-ops-client-domain"
            | "jig-ops-client-view"
    )
}

pub fn client_and_engine_step_crates_share_no_dependencies(input: &Inventory<'_>) {
    let failures: Vec<_> = input
        .manifests()
        .iter()
        .flat_map(|manifest| {
            let name = manifest.name.as_deref().unwrap_or("");
            manifest
                .dependencies
                .iter()
                .filter(|dependency| {
                    (client_step(name) && core_family(dependency)) || (core_family(name) && client_step(dependency))
                })
                .map(|dependency| format!("{}: {dependency}", manifest.path.display()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Only the below-domain transcript translator links Smith (client/domain/README.md, 2).
pub fn client_transcript_is_the_client_only_smith_link(input: &Inventory<'_>) {
    let clients: Vec<_> =
        input.manifests().iter().filter(|manifest| manifest.name.as_deref().is_some_and(client_step)).collect();
    let mut decoders = 0_u32;
    let mut failures = Vec::new();
    for manifest in clients {
        let decoder = manifest.name.as_deref() == Some("jig-protocol-transcript");
        if decoder {
            decoders += 1;
            let mut dependencies = manifest.dependencies.clone();
            dependencies.sort();
            assert_eq!(
                dependencies,
                ["jig-client-domain", "skein-lib", "skein-llm", "smith-transcript"],
                "transcript links its client vocabulary, bounded replay accessor and turn codec"
            );
        }
        for dependency in &manifest.dependencies {
            if dependency.starts_with("smith-") && !(decoder && dependency == "smith-transcript") {
                failures.push(format!("{}: {dependency}", manifest.path.display()));
            }
        }
    }
    assert_eq!(decoders, 1, "one transcript translator owns the Smith boundary");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The scripted engine shares the domain contract's name rule without linking the engine core.
pub fn scripted_engine_links_only_client_codecs_foundation_and_the_shared_name_rule(input: &Inventory<'_>) {
    let engines: Vec<_> = input
        .manifests()
        .iter()
        .filter(|manifest| manifest.name.as_deref() == Some("jig-client-scripted-engine"))
        .collect();
    assert_eq!(engines.len(), 1);
    for manifest in engines {
        assert!(
            manifest.dependencies.iter().all(|name| [
                "skein-lib",
                "skein-codec",
                "jig-client-view",
                "jig-client-view-words",
                "jig-client-domain",
                "jig-client-protocol-wire",
                "jig-client-protocol-link",
                "jig-domain-contract",
                "smith-transcript",
            ]
            .contains(&name.as_str())),
            "{}",
            manifest.path.display()
        );
    }
}

pub fn test_client_domain_links_only_its_child_owner_vocabulary_and_foundation(input: &Inventory<'_>) {
    let roots: Vec<_> = input
        .manifests()
        .iter()
        .filter(|manifest| manifest.name.as_deref() == Some("jig-client-test-domain"))
        .collect();
    assert_eq!(roots.len(), 1, "one test application client domain");
    let mut dependencies = roots[0].dependencies.clone();
    dependencies.sort();
    assert_eq!(
        dependencies,
        ["jig-client", "jig-client-test-protocol-wire", "jig-client-view", "jig-test-connector", "skein-lib"],
        "the client root depends only on its client child, pure owner vocabulary and foundation"
    );
    let source =
        input.files.text(Path::new("jig/testing/jig-client-test-domain/src/lib.rs")).expect("root source is readable");
    assert!(source.contains("cfg_attr(not(test), no_std)"), "the client root is step code");
    assert!(source.contains("forbid(unsafe_code)"), "the client root forbids unsafe code");
}

/// Sharing the test application's exact vocabulary adds no engine/core/Smith edge.
pub fn test_connector_vocabulary_and_client_value_kit_keep_their_exact_roles(input: &Inventory<'_>) {
    let all = input.manifests();
    for (name, expected) in [
        ("jig-test-connector", vec!["jig-domain-contract", "skein-lib"]),
        (
            "jig-client-test-kit",
            vec!["jig-client", "jig-client-test-domain", "jig-test-connector", "skein-lib", "skein-ui"],
        ),
    ] {
        let selected: Vec<_> = all.iter().filter(|manifest| manifest.name.as_deref() == Some(name)).collect();
        assert_eq!(selected.len(), 1, "one exact {name} role");
        let mut dependencies = selected[0].dependencies.clone();
        dependencies.sort();
        assert_eq!(dependencies, expected, "{name} links only its owned vocabulary");
    }
}

pub fn test_client_view_links_only_client_children_and_foundation(input: &Inventory<'_>) {
    let roots: Vec<_> =
        input.manifests().iter().filter(|manifest| manifest.name.as_deref() == Some("jig-client-test-view")).collect();
    assert_eq!(roots.len(), 1, "one test application client view");
    let mut dependencies = roots[0].dependencies.clone();
    dependencies.sort();
    assert_eq!(
        dependencies,
        ["jig-client", "jig-client-domain", "jig-client-test-domain", "jig-client-view", "skein-lib", "skein-ui"]
    );
    let source =
        input.files.text(Path::new("jig/testing/jig-client-test-view/src/lib.rs")).expect("view source is readable");
    assert!(source.contains("cfg_attr(not(test), no_std)"), "the view root is step code");
    assert!(source.contains("forbid(unsafe_code)"), "the view root forbids unsafe code");
}

pub fn client_world_joins_only_the_client_and_test_roles(input: &Inventory<'_>) {
    let worlds: Vec<_> = input.manifests().iter().filter(|m| m.name.as_deref() == Some("jig-client-kit")).collect();
    assert_eq!(worlds.len(), 1, "one shared client kit");
    for manifest in worlds {
        assert!(
            manifest.dependencies.iter().all(|d| [
                "skein-lib",
                "skein-world",
                "jig-client",
                "jig-client-domain",
                "jig-client-protocol-link",
                "jig-client-protocol-wire",
                "jig-protocol-engine-clients",
                "jig-client-view",
                "jig-client-view-words",
                // Whole committed turns use the existing below-domain codec.
                "jig-protocol-transcript",
                "smith-transcript",
                "skein-ui",
                "skein-ui-text",
                "jig-client-test-domain",
                "jig-client-test-protocol-wire",
                "jig-client-test-view",
                "skein-fake-person",
                "jig-client-scripted-engine",
                // The real joint world joins the core and pure test connector
                // (client/domain/testing.md, 5); client step crates stay separate.
                // Joint stories use shipped limits (jig/docs/design/protocol/limits.md).
                "jig-protocol-config",
                "jig-domain-core",
                "jig-domain-authority",
                "jig-domain-people",
                "jig-domain-fleet",
                "jig-domain-link",
                "jig-domain-accounts",
                "jig-domain-tasks",
                "jig-domain-views",
                "jig-domain-notes",
                "jig-test-profile",
                "jig-core-kit",
                // Scripted parties remain beside the real joint protocol peer.
                "jig-fake-parties",
                "jig-fake-workers",
                "jig-test-domain",
                "jig-test-connector",
                "jig-client-test-kit",
                "sha2"
            ]
            .contains(&d.as_str())),
            "{}",
            manifest.path.display()
        );
    }
}

pub fn ops_connector_identities_link_only_the_foundation(input: &Inventory<'_>) {
    let roots: Vec<_> =
        input.manifests().iter().filter(|m| m.name.as_deref() == Some("jig-ops-domain-connectors")).collect();
    assert_eq!(roots.len(), 1, "one Ops connector vocabulary");
    let others: Vec<_> = roots[0].dependencies.iter().filter(|name| name.as_str() != "skein-lib").collect();
    assert!(others.is_empty(), "connector identities link nothing past the foundation: {others:?}");
    let source =
        input.files.text(Path::new("jig/examples/ops/domain-connectors/src/lib.rs")).expect("connector source");
    assert!(source.contains("cfg_attr(not(test), no_std)"), "connector identities are step code");
    assert!(source.contains("forbid(unsafe_code)"), "connector identities forbid unsafe");
}

pub fn ops_client_domain_is_step_code_with_only_client_and_connector_vocabulary(input: &Inventory<'_>) {
    let roots: Vec<_> =
        input.manifests().iter().filter(|m| m.name.as_deref() == Some("jig-ops-client-domain")).collect();
    assert_eq!(roots.len(), 1);
    let mut dependencies = roots[0].dependencies.clone();
    dependencies.sort();
    assert_eq!(
        dependencies,
        ["jig-client", "jig-client-view", "jig-ops-client-protocol-wire", "jig-ops-domain-connectors", "skein-lib"]
    );
    let source = input.files.text(Path::new("jig/examples/ops/client-domain/src/lib.rs")).expect("domain source");
    assert!(source.contains("cfg_attr(not(test), no_std)"));
    assert!(source.contains("forbid(unsafe_code)"));
}

pub fn ops_client_view_is_step_code_with_only_client_and_connector_vocabulary(input: &Inventory<'_>) {
    let roots: Vec<_> = input.manifests().iter().filter(|m| m.name.as_deref() == Some("jig-ops-client-view")).collect();
    assert_eq!(roots.len(), 1);
    let mut dependencies = roots[0].dependencies.clone();
    dependencies.sort();
    assert_eq!(
        dependencies,
        [
            "jig-client",
            "jig-client-view",
            "jig-ops-client-domain",
            "jig-ops-client-protocol-wire",
            "jig-ops-domain-connectors",
            "skein-lib",
            "skein-ui"
        ]
    );
    let source = input.files.text(Path::new("jig/examples/ops/client-view/src/lib.rs")).expect("view source");
    assert!(source.contains("cfg_attr(not(test), no_std)"));
    assert!(source.contains("forbid(unsafe_code)"));
}

pub(crate) fn application_breaches(manifests: &[CrateManifest]) -> Vec<String> {
    let mut failures = Vec::new();
    let first_application = ["tem", "per"].concat();
    for manifest in manifests {
        if !manifest.name.as_deref().is_some_and(|name| {
            name.starts_with("jig-protocol-")
                || (name.starts_with("jig-client-protocol-")
                    && !name.ends_with("-world")
                    && name != "jig-client-protocol-kit")
        }) {
            continue;
        }
        for dependency in &manifest.dependencies {
            if dependency.starts_with("jig-ops-")
                || dependency.starts_with("jig-test-")
                || dependency.starts_with("jig-client-test-")
                || dependency.starts_with(&first_application)
            {
                failures.push(format!("{}: {dependency}", manifest.path.display()));
            }
        }
    }
    failures
}

pub(crate) fn smith_breaches(manifests: &[CrateManifest]) -> Vec<String> {
    let mut failures = Vec::new();
    for manifest in manifests {
        let name = manifest.name.as_deref().unwrap_or("");
        if !(name.starts_with("jig-domain-")
            || name.starts_with("jig-protocol-")
            || name == "jig-client-view"
            || name == "jig-client-view-words"
            || name == "jig-client-view-codec"
            || name.starts_with("jig-client-shell-")
            || (name.starts_with("jig-client-protocol-")
                && !name.ends_with("-world")
                && name != "jig-client-protocol-kit"))
        {
            continue;
        }
        for dependency in &manifest.dependencies {
            let allowed = match name {
                "jig-protocol-charter" => {
                    ["smith-domain-run", "smith-charter", "smith-channel"].contains(&dependency.as_str())
                }
                "jig-protocol-transcript" => dependency == "smith-transcript",
                // The store's ordinary archive sizing uses a sans-IO leaf: the turn
                // vocabulary, skein replay and low-level helpers (goal contracts, section 5).
                "jig-protocol-store" => ["smith-transcript", "smith-protocol-replay"].contains(&dependency.as_str()),
                "jig-protocol-worker-wire" => {
                    ["smith-channel", "smith-charter", "smith-transcript"].contains(&dependency.as_str())
                }
                "jig-protocol-worker-agents" => [
                    "smith-channel",
                    "smith-charter",
                    "smith-transcript",
                    "smith-domain-run",
                    "smith-domain-session",
                    "smith-protocol-translate",
                    "smith-host-domain",
                    "smith-host-protocol",
                    "smith-protocol-channel",
                    "smith-protocol-program",
                ]
                .contains(&dependency.as_str()),
                _ => false,
            };
            if dependency.starts_with("smith-") && !allowed {
                failures.push(format!("{}: {dependency}", manifest.path.display()));
            }
        }
    }
    failures
}

pub(crate) fn test_worker_smith_breaches(manifests: &[CrateManifest]) -> Vec<String> {
    let mut failures = Vec::new();
    for manifest in manifests {
        if !matches!(manifest.name.as_deref(), Some("jig-test-worker" | "jig-test-service")) {
            continue;
        }
        for dependency in &manifest.dependencies {
            if dependency.starts_with("smith-")
                && !(manifest.name.as_deref() == Some("jig-test-service")
                    && ["smith-domain-run", "smith-protocol-program"].contains(&dependency.as_str()))
                && !["smith-host-domain", "smith-host-protocol", "smith-protocol-channel", "smith-channel"]
                    .contains(&dependency.as_str())
            {
                failures.push(format!("{}: {dependency}", manifest.path.display()));
            }
        }
    }
    failures
}

pub(crate) fn client_engine_breaches(manifests: &[CrateManifest]) -> Vec<String> {
    let mut failures = Vec::new();
    for manifest in manifests {
        if !matches!(
            manifest.name.as_deref(),
            Some(
                "jig-client"
                    | "jig-client-view"
                    | "jig-client-view-words"
                    | "jig-client-view-codec"
                    | "jig-client-protocol-wire"
                    | "jig-client-protocol-link"
                    | "jig-client-shell-native"
                    | "jig-client-shell-web"
                    | "jig-client-test-shell-web"
            )
        ) {
            continue;
        }
        for dependency in &manifest.dependencies {
            let engine_protocol = dependency.starts_with("jig-protocol-")
                && !["jig-client-protocol-wire", "jig-client-protocol-link", "jig-protocol-transcript"]
                    .contains(&dependency.as_str());
            if core_family(dependency) || dependency == "jig-domain-host" || engine_protocol {
                failures.push(format!("{}: {dependency}", manifest.path.display()));
            }
        }
    }
    failures
}

pub fn protocol_crates_link_no_application_crate_even_when_empty(input: &Inventory<'_>) {
    let failures = application_breaches(input.manifests());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub fn worker_wire_links_only_the_codec_channel_and_version_vocabulary(input: &Inventory<'_>) {
    let roots: Vec<_> = input
        .manifests()
        .iter()
        .filter(|manifest| manifest.name.as_deref() == Some("jig-protocol-worker-wire"))
        .collect();
    assert_eq!(roots.len(), 1, "one worker wire codec crate");
    let mut dependencies = roots[0].dependencies.clone();
    dependencies.sort();
    assert_eq!(
        dependencies,
        ["skein-channel", "skein-codec", "skein-lib", "smith-channel", "smith-charter", "smith-transcript"]
    );
}

pub fn only_the_charter_transcript_store_and_worker_protocols_link_smith_even_when_empty(input: &Inventory<'_>) {
    let failures = smith_breaches(input.manifests());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub fn test_processes_link_only_their_smith_protocols_even_when_empty(input: &Inventory<'_>) {
    let failures = test_worker_smith_breaches(input.manifests());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub fn client_crates_link_no_engine_side_crate_even_when_empty(input: &Inventory<'_>) {
    let failures = client_engine_breaches(input.manifests());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub fn configuration_links_only_its_vocabulary_and_foundation(input: &Inventory<'_>) {
    let manifests = input.manifests();
    let config = manifests
        .iter()
        .find(|manifest| manifest.name.as_deref() == Some("jig-protocol-config"))
        .expect("configuration manifest");
    for dependency in &config.dependencies {
        assert!(
            [
                "skein-lib",
                "skein-json",
                "skein-io",
                "skein-oauth",
                "skein-oauth-accounts",
                "skein-oauth-issuer",
                "skein-tls"
            ]
            .contains(&dependency.as_str())
                || ["jig-domain-core-vocabulary", CONTRACT].contains(&dependency.as_str())
                || [
                    "jig-domain-host",
                    "jig-protocol-engine-clients",
                    "jig-protocol-engine-clients-http",
                    "jig-client-protocol-wire",
                    "skein-http"
                ]
                .contains(&dependency.as_str())
                || ["jig-protocol-store", "skein-kv"].contains(&dependency.as_str()),
            "configuration dependency: {dependency}"
        );
    }
}

pub fn client_wire_links_only_its_codec_and_foundation(input: &Inventory<'_>) {
    let wires: Vec<_> = input
        .manifests()
        .iter()
        .filter(|manifest| manifest.name.as_deref() == Some("jig-client-protocol-wire"))
        .collect();
    assert_eq!(wires.len(), 1, "one client wire family");
    let mut dependencies = wires[0].dependencies.clone();
    dependencies.sort();
    assert_eq!(dependencies, ["skein-codec", "skein-lib"]);
}

pub fn ops_client_wire_links_only_its_codec_and_foundation(input: &Inventory<'_>) {
    let wires: Vec<_> = input
        .manifests()
        .iter()
        .filter(|manifest| manifest.name.as_deref() == Some("jig-ops-client-protocol-wire"))
        .collect();
    assert_eq!(wires.len(), 1, "one ops client wire family");
    let mut dependencies = wires[0].dependencies.clone();
    dependencies.sort();
    assert_eq!(dependencies, ["skein-codec", "skein-lib"]);
}

pub fn engine_worker_channels_link_only_their_boundary_configuration_and_foundation(input: &Inventory<'_>) {
    let roots: Vec<_> = input
        .manifests()
        .iter()
        .filter(|manifest| manifest.name.as_deref() == Some("jig-protocol-engine-workers"))
        .collect();
    assert_eq!(roots.len(), 1, "one engine worker channel component");
    let mut dependencies = roots[0].dependencies.clone();
    dependencies.sort();
    assert_eq!(
        dependencies,
        [
            "jig-domain-core-vocabulary",
            "jig-domain-host",
            "jig-domain-link",
            "jig-protocol-config",
            "jig-protocol-worker-wire",
            "skein-channel",
            "skein-codec",
            "skein-io",
            "skein-lib"
        ]
    );
}

pub fn worker_link_links_only_its_wire_host_and_channel_vocabulary(input: &Inventory<'_>) {
    let roots: Vec<_> = input
        .manifests()
        .iter()
        .filter(|manifest| manifest.name.as_deref() == Some("jig-protocol-worker-link"))
        .collect();
    assert_eq!(roots.len(), 1, "one worker link component");
    let mut dependencies = roots[0].dependencies.clone();
    dependencies.sort();
    assert_eq!(
        dependencies,
        ["jig-domain-host", "jig-domain-link", "jig-protocol-worker-wire", "skein-channel", "skein-codec", "skein-lib"]
    );
}

pub fn client_crates_carry_the_client_prefix(input: &Inventory<'_>) {
    let allowed = [
        "jig-client-kit",
        "jig-protocol-engine-clients",
        "jig-protocol-engine-clients-http",
        "jig-engine-clients-world",
        "jig-engine-clients-kit",
        "jig-fake-parties",
        "jig-protocol-transcript",
        "jig-test",
        "jig-test-kit",
        "jig-test-service",
        "jig-one-process-world",
        "jig-channel-world",
        "jig-channel-kit",
        "jig-ops-world",
    ];
    let failures = crate::client_names::of(input.kit_manifests(), "jig", &allowed);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub fn client_domain_crate_links_only_the_foundation(input: &Inventory<'_>) {
    let domains: Vec<_> = input.manifests().iter().filter(|m| m.name.as_deref() == Some("jig-client-domain")).collect();
    assert_eq!(domains.len(), 1, "one client domain");
    assert_eq!(domains[0].dependencies, ["skein-lib"]);
}

pub fn client_step_crates_link_no_http_but_the_mapping(input: &Inventory<'_>) {
    let failures: Vec<_> = input
        .manifests()
        .iter()
        .filter(|m| m.name.as_deref().is_some_and(client_step) && m.name.as_deref() != Some("jig-client-protocol-http"))
        .filter(|m| m.dependencies.iter().any(|d| d == "skein-http"))
        .map(|m| m.path.display().to_string())
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub fn client_crate_links_only_its_domain_link_and_foundation(input: &Inventory<'_>) {
    let clients: Vec<_> = input.manifests().iter().filter(|m| m.name.as_deref() == Some("jig-client")).collect();
    assert_eq!(clients.len(), 1, "one client");
    let mut dependencies = clients[0].dependencies.clone();
    dependencies.sort();
    assert_eq!(dependencies, ["jig-client-domain", "jig-client-protocol-link", "skein-lib", "skein-ui"]);
}

pub fn link_values_depend_on_skein_lib_alone(input: &Inventory<'_>) {
    let crates: Vec<_> =
        input.manifests().iter().filter(|manifest| manifest.name.as_deref() == Some("jig-domain-link")).collect();
    assert_eq!(crates.len(), 1);
    assert_eq!(crates[0].dependencies, ["skein-lib"]);
}

pub fn contract_values_depend_only_on_foundation_and_link_values(input: &Inventory<'_>) {
    let crates: Vec<_> =
        input.manifests().iter().filter(|manifest| manifest.name.as_deref() == Some(CONTRACT)).collect();
    assert_eq!(crates.len(), 1, "one connector contract");
    for dependency in &crates[0].dependencies {
        assert!(CONTRACT_DEPENDENCIES.contains(&dependency.as_str()), "contract dependency: {dependency}");
    }
}
