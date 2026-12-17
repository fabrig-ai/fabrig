//! The repository step's temper checks (tools/repository-step/design.md, 2).

use std::path::{Path, PathBuf};

use super::support::snapshot;
use fabrig_boundary::codecs::dependency_prefix_findings;

#[test]
fn client_crates_carry_the_client_prefix() {
    // The playground composes the engine, worker and visitor (temper/docs/design/playground.md, 3).
    let breaches = jig_boundary::client_names::breaches(
        &super::jig::files_under("temper"),
        Path::new("temper"),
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
    let qa = snapshot().text(Path::new("temper/docs/development/qa.md")).expect("read the QA walk");
    let setup = qa.find("temper ctl DIR forge setup --org work --repository hello --key setup").expect("QA setup");
    let funding = qa.find("temper ctl DIR project fund PROJECT PERIOD").expect("QA period funding");
    assert!(setup < funding, "QA must create a project before funding it");
    assert!(!qa.contains("first start already makes project 1"));
}

#[test]
fn stock_constants_cite_bounds_not_test_worlds() {
    let snapshot = snapshot();
    let crates = snapshot.root().join("temper/crates");
    for package in ["temper-service-core", "temper-forge-setup", "temper-box-machine"] {
        let path = crates.join(package).join("src/limits.rs");
        let source = snapshot.text(&path).expect("read limits source");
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
    fabrig_boundary::temper_process::check(snapshot());
}

#[test]
fn the_dev_text_equals_the_deployed_layout_guards_copy() {
    let snapshot = snapshot();
    let fixtures = Path::new("temper/crates/temper-protocol-store/src/tests/fixtures");
    let guard = Path::new("temper/tests/codec-sweeps/deployed");
    for (build, fixture) in
        [("13efa77461", "dev-store-v25.schema"), ("050b8fe3d20e", "dev-050b8fe3d20e-store-v25.schema")]
    {
        let dev = snapshot.bytes(&fixtures.join(fixture)).expect("read protocol-store's dev layout fixture");
        let deployed =
            snapshot.bytes(&guard.join(build).join("temper-store-v25.schema")).expect("read deployed layout");
        assert!(dev == deployed, "{build}: the step fixture and guard keep the same verbatim dev store-v25 text");
    }
}

#[test]
fn handed_preview_capability_matches_the_bundles_and_service_fixture() {
    const DECLARATION: &str = "<meta name=\"temper-handed-preview\" content=\"static\">";
    let tree = snapshot();
    let temper = Path::new("temper");
    let shell = "crates/temper-client-shell-web";
    let playground_crate = "crates/temper-playground-page";
    let script = tree.text(&temper.join("scripts/bundle.sh")).expect("bundle script");
    let (setup, builds) =
        script.split_once("if [ \"$playground\" = false ]; then\n").expect("application build branch");
    let (application, playground) = builds.split_once("\nelse\n").expect("separate playground branch");
    let shell_assignment = format!("shell={shell}");
    let playground_assignment = format!("page={playground_crate}");
    assert!(setup.lines().any(|line| line == shell_assignment));
    assert_eq!(application.matches("--page ").count(), 1);
    assert!(application.contains("--page \"$shell/page.html\""));
    assert!(!playground.contains("$shell/page.html"));
    assert_eq!(playground.matches("--page ").count(), 2);
    assert!(playground.lines().any(|line| line.trim() == playground_assignment));
    for name in ["index.html", "hosted.html"] {
        assert!(playground.contains(&format!("--page \"$page/playground/{name}\"")));
        let path = temper.join(playground_crate).join("playground").join(name);
        let page = tree.text(&path).expect("playground template");
        assert!(!page.contains("temper-handed-preview"), "{name} does not advertise the reader");
    }

    // The nested build selects the same page in temper-client-bundle's command test.
    let page = tree.text(&temper.join(shell).join("page.html")).expect("application template");
    let (preamble, _) = page.split_once("</head>").expect("application page head");
    assert!(preamble.lines().any(|line| line.trim() == DECLARATION), "the shipped head declares the static reader");
    let fixture = tree
        .text(&temper.join("crates/temper-engine-service-component/src/tests/fixtures/marked-page.html"))
        .expect("the service's marked page fixture");
    let (fixture_preamble, _) = fixture.split_once("</head>").expect("fixture page head");
    assert_eq!(preamble, fixture_preamble, "the service consumes the shipped declaration in its head context");
}

#[test]
fn no_source_of_the_bundle_or_the_servers_pages_names_the_old_mark() {
    let snapshot = snapshot();
    let crates = Path::new("temper/crates");
    let component = crates.join("temper-engine-service-component/src");
    let mut files = vec![
        component.join("clients/google/pages.rs"),
        component.join("setup/routes.rs"),
        component.join("clients/no-bundle.html"),
        component.join("clients/playground-headers"),
    ];
    for directory in [
        "temper/crates/temper-client-web-page/src",
        "temper/crates/temper-playground-page/playground",
        "temper/crates/temper-playground-page/src",
    ] {
        snapshot.check_directory(Path::new(directory)).expect("bundle source directory");
        files.extend(snapshot.under(directory).iter().map(PathBuf::from));
    }
    files.sort();
    for path in files {
        let source = snapshot.text(&path).expect("bundle or server page source is text");
        assert!(
            !source.to_ascii_lowercase().contains("#b8664e"),
            "old mark in {}",
            snapshot.root().join(path).display()
        );
    }
}

#[test]
fn one_landing_milestone_file_matches_the_draft_byte_for_byte() {
    let snapshot = snapshot();
    let draft = snapshot.text(Path::new("temper/docs/design/draft/ways-gallery.md")).expect("gallery draft");
    let (_, section) = draft.split_once("### 2.6 One-landing milestone\n").expect("section 2.6");
    let (_, example) = section.split_once("```toml\n").expect("the way's TOML block");
    let (text, _) = example.split_once("```").expect("the end of the block");
    let file = snapshot
        .text(Path::new(
            "temper/tests/engine/domain/tests/suite/forge_routes/gallery/fixtures/one-landing-milestone.toml",
        ))
        .expect("project way fixture");
    assert_eq!(file.as_bytes(), text.as_bytes());
}
