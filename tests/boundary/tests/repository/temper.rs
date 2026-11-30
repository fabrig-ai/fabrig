//! The repository step's temper checks (tools/repository-step/design.md, 2).

use std::fs;

#[test]
fn client_crates_carry_the_client_prefix() {
    let root = skein_scratch::paths::workspace().join("temper");
    // The playground composes the engine, worker and visitor (temper/docs/design/playground.md, 3).
    let breaches = jig_boundary::client_names::breaches(
        &root,
        "temper",
        &[
            // The client's thin binary calls its prefixed shell (temper/docs/design/cli/README.md, 2).
            "temper",
            "temper-box-shell",
            // Both binaries share their start helpers (temper/docs/design/client/README.md, 2).
            "temper-shell",
            // The engine's host composes the service and bundle (temper/docs/design/protocol/components.md).
            "temper-engine-shell",
            // The setup host is shared by the engine's commands (temper/docs/design/protocol/setup/crate-layout.md, 1).
            "temper-forge-setup-shell",
            // The engine world and shared fixtures keep their test-kit names
            // (temper/docs/design/testing/README.md, 5).
            "temper-engine-domain-world",
            "temper-box-kit",
            "temper-fixtures",
            "temper-landing-fixtures",
            "temper-test-env",
            "temper-one-process-world",
            "temper-real-loop-world",
            "temper-playground",
            // The playground's page is the playground's entry crate (temper/docs/design/playground.md, 3).
            "temper-playground-page",
            "temper-playground-world",
            // The native journey world composes the service and box peer
            // (temper/docs/design/client/journey-walks.md, 3.2, and temper/docs/design/client/journey-walks-world.md, 1.4).
            "temper-client-walk-world",
        ],
    );
    assert!(breaches.is_empty(), "client crates without the temper-client- prefix: {}", breaches.join(", "));
}

#[test]
fn the_setup_style_holds_the_pages_sheets_rules() {
    let root = skein_scratch::paths::workspace();
    let sheet = fs::read_to_string(root.join("temper/crates/temper-client-shell-web/files/pages.css"))
        .expect("web shell's page stylesheet");
    let (_, rules) = sheet.split_once("*/").expect("page stylesheet's opening comment");
    let style: String = std::str::from_utf8(temper_engine_service_component::setup::INLINE_STYLE)
        .expect("inline stylesheet is UTF-8")
        .split_whitespace()
        .collect();
    for rule in rules.split_inclusive('}') {
        let rule = rule.trim();
        if rule.is_empty() || rule.starts_with("@font-face") {
            continue;
        }
        let normalized: String = rule.split_whitespace().collect();
        assert!(style.contains(&normalized), "missing stylesheet rule: {rule}");
    }
}

#[test]
fn no_source_of_the_bundle_or_the_servers_pages_names_the_old_mark() {
    let crates = skein_scratch::paths::workspace().join("temper/crates");
    let component = crates.join("temper-engine-service-component/src");
    let mut files = vec![
        component.join("clients/google/pages.rs"),
        component.join("setup/routes.rs"),
        component.join("clients/no-bundle.html"),
        component.join("clients/playground-headers"),
    ];
    let mut directories = vec![
        crates.join("temper-client-web-page/src"),
        crates.join("temper-playground-page/playground"),
        crates.join("temper-playground-page/src"),
    ];
    while let Some(directory) = directories.pop() {
        for entry in fs::read_dir(directory).expect("bundle source directory") {
            let path = entry.expect("bundle source entry").path();
            if path.is_dir() {
                directories.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files.sort();
    for path in files {
        let source = fs::read_to_string(&path).expect("bundle or server page source is text");
        assert!(!source.to_ascii_lowercase().contains("#b8664e"), "old mark in {}", path.display());
    }
}
