//! The repository step's temper checks (tools/repository-step/design.md, 2).

use std::fs;

use fabrig_boundary::codecs::dependency_prefix_findings;
use skein_scratch::paths;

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
            "temper-reference-settings",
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
fn the_box_depends_on_no_temper_crate_but_the_setup() {
    let packages = super::codecs::workspace_packages();
    let failures = dependency_prefix_findings(&packages, "temper-box-machine", "temper-", "temper-forge-setup");
    assert!(failures.is_empty(), "Box dependency findings:\n{}", failures.join("\n"));
}

#[test]
fn box_walk_creates_a_project_before_it_is_funded() {
    let root = skein_scratch::paths::workspace();
    let qa = fs::read_to_string(root.join("temper/docs/development/qa.md")).expect("read the QA walk");
    let setup = qa.find("temper ctl DIR forge setup --org work --repository hello --key setup").expect("QA setup");
    let funding = qa.find("temper ctl DIR project fund PROJECT PERIOD").expect("QA period funding");
    assert!(setup < funding, "QA must create a project before funding it");
    assert!(!qa.contains("first start already makes project 1"));
}

#[test]
fn stock_constants_cite_bounds_not_test_worlds() {
    let crates = paths::workspace().join("temper/crates");
    for package in ["temper-service-core", "temper-forge-setup", "temper-box-machine"] {
        let path = crates.join(package).join("src/limits.rs");
        let source = fs::read_to_string(&path).expect("read limits source");
        for line in source.lines() {
            if !line.trim_start().starts_with("//") {
                continue;
            }
            for citation in [" world", " fixture", " story", "tests/", "from a test", "from the test"] {
                assert!(!line.contains(citation), "{}: test-world source: {line}", path.display());
            }
        }
    }
}

#[test]
fn process_and_file_locks_stay_in_their_declared_modules() {
    fabrig_boundary::temper_process::check(&paths::workspace());
}

#[test]
fn the_dev_text_equals_the_deployed_layout_guards_copy() {
    let root = paths::workspace();
    let dev = fs::read(root.join("temper/crates/temper-protocol-store/src/tests/fixtures/dev-store-v25.schema"))
        .expect("read protocol-store's dev layout fixture");
    let deployed = fs::read(root.join("temper/tests/codecs/deployed/13efa77461/temper-store-v25.schema"))
        .expect("read the deployed dev layout");
    assert!(dev == deployed, "the step fixture and guard keep the same verbatim dev store-v25 text");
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

#[test]
fn one_landing_milestone_file_matches_the_draft_byte_for_byte() {
    let root = skein_scratch::paths::workspace().join("temper");
    let draft = std::fs::read_to_string(root.join("docs/design/draft/ways-gallery.md")).expect("gallery draft");
    let (_, section) = draft.split_once("### 2.6 One-landing milestone\n").expect("section 2.6");
    let (_, example) = section.split_once("```toml\n").expect("the way's TOML block");
    let (text, _) = example.split_once("```").expect("the end of the block");
    let file = std::fs::read_to_string(root.join("crates/temper-protocol-ways/src/gallery/one-landing-milestone.toml"))
        .expect("built way file");
    assert_eq!(file.as_bytes(), text.as_bytes());
}
