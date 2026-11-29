use crate::manifest::parse_manifest;
use crate::tree::graph::{
    application_breaches, client_engine_breaches, client_step, core_breaches, smith_breaches,
    test_worker_smith_breaches,
};
use std::path::PathBuf;

#[test]
fn client_roles_cover_step_crates_and_exclude_the_world() {
    assert!(client_step("jig-client-view"));
    assert!(client_step("jig-client-view-words"));
    assert!(client_step("jig-protocol-transcript"));
    assert!(client_step("jig-client-test-domain"));
    assert!(client_step("jig-client-test-view"));
    assert!(client_step("jig-ops-domain-connectors"));
    assert!(!client_step("jig-client-world"));
    assert!(!client_step("jig-client-scripted-engine"));
}

#[test]
fn a_protocol_crate_naming_an_ops_crate_is_reported() {
    let manifest = parse_manifest(
        PathBuf::from("fixture/tools/Cargo.toml"),
        "[package]\nname = \"jig-protocol-tools\"\n[dependencies]\njig-ops-domain.workspace = true\n",
    );
    assert_eq!(application_breaches(&[manifest]), ["fixture/tools/Cargo.toml: jig-ops-domain"]);
}

#[test]
fn a_protocol_crate_linking_smith_is_reported_unless_charter_or_transcript() {
    let tools = parse_manifest(
        PathBuf::from("fixture/tools/Cargo.toml"),
        "[package]\nname = \"jig-protocol-tools\"\n[dependencies]\nsmith-charter.workspace = true\n",
    );
    let charter = parse_manifest(
        PathBuf::from("fixture/charter/Cargo.toml"),
        "[package]\nname = \"jig-protocol-charter\"\n[dependencies]\nsmith-charter.workspace = true\n",
    );
    assert_eq!(smith_breaches(&[tools, charter]), ["fixture/tools/Cargo.toml: smith-charter"]);
}

#[test]
fn the_store_links_smiths_transcript_but_no_other_agent_crate() {
    for name in ["jig-protocol-store", "jig-protocol-transcript"] {
        let source = format!(
            "[package]\nname = \"{name}\"\n[dependencies]\nsmith-transcript.workspace = true\nsmith-charter.workspace = true\nsmith-domain.workspace = true\n"
        );
        let manifest = parse_manifest(PathBuf::from("fixture/store/Cargo.toml"), &source);
        assert_eq!(
            smith_breaches(&[manifest]),
            ["fixture/store/Cargo.toml: smith-charter", "fixture/store/Cargo.toml: smith-domain"],
            "{name} permits only the transcript vocabulary"
        );
    }
}

#[test]
fn the_test_service_may_link_the_program_protocol() {
    let service = parse_manifest(
        PathBuf::from("fixture/service/Cargo.toml"),
        "[package]\nname = \"jig-test-service\"\n[dependencies]\nsmith-protocol-program.workspace = true\n",
    );
    assert_eq!(test_worker_smith_breaches(&[service]).len(), 0);
}

#[test]
fn the_test_worker_must_not_link_the_program_protocol() {
    let worker = parse_manifest(
        PathBuf::from("fixture/worker/Cargo.toml"),
        "[package]\nname = \"jig-test-worker\"\n[dependencies]\nsmith-protocol-program.workspace = true\n",
    );
    assert_eq!(test_worker_smith_breaches(&[worker]), ["fixture/worker/Cargo.toml: smith-protocol-program"]);
}

#[test]
fn a_test_service_linking_smith_charter_is_reported() {
    let manifest = parse_manifest(
        PathBuf::from("fixture/service/Cargo.toml"),
        "[package]\nname = \"jig-test-service\"\n[dependencies]\nsmith-charter.workspace = true\n",
    );
    assert_eq!(test_worker_smith_breaches(&[manifest]), ["fixture/service/Cargo.toml: smith-charter"]);
}

#[test]
fn a_native_shell_naming_the_store_is_reported() {
    let manifest = parse_manifest(
        PathBuf::from("fixture/shell/Cargo.toml"),
        "[package]\nname = \"jig-client-shell-native\"\n[dependencies]\njig-protocol-store.workspace = true\n",
    );
    assert_eq!(client_engine_breaches(&[manifest]), ["fixture/shell/Cargo.toml: jig-protocol-store"]);
}

#[test]
fn the_identity_dependency_is_allowed_for_the_test_service_alone() {
    for (label, name, dependency, expected) in [
        ("service identity", "jig-test-service", "smith-domain-run", Vec::<String>::new()),
        ("worker identity", "jig-test-worker", "smith-domain-run", vec!["fixture/Cargo.toml: smith-domain-run".into()]),
        ("service domain", "jig-test-service", "smith-domain", vec!["fixture/Cargo.toml: smith-domain".into()]),
    ] {
        let manifest = parse_manifest(
            PathBuf::from("fixture/Cargo.toml"),
            &format!("[package]\nname = \"{name}\"\n[dependencies]\n{dependency}.workspace = true\n"),
        );
        assert_eq!(test_worker_smith_breaches(&[manifest]), expected, "{label}");
    }
}

#[test]
fn a_crate_on_the_client_without_the_prefix_is_reported() {
    let page = parse_manifest(
        PathBuf::from("fixture/page/Cargo.toml"),
        "[package]\nname = \"jig-page\"\n[dependencies]\njig-client.workspace = true\n",
    );
    let client = parse_manifest(PathBuf::from("fixture/client/Cargo.toml"), "[package]\nname = \"jig-client\"\n");
    assert_eq!(crate::client_names::of(&[page, client], "jig", &[]), ["jig-page"]);
}

#[test]
fn a_crate_named_as_a_view_without_the_prefix_is_reported() {
    let page = parse_manifest(
        PathBuf::from("fixture/page/Cargo.toml"),
        "[package]\nname = \"jig-pages-view\"\n[dependencies]\nskein-lib.workspace = true\n",
    );
    assert_eq!(crate::client_names::of(&[page], "jig", &[]), ["jig-pages-view"]);
}

#[test]
fn accounts_cannot_depend_on_fleet() {
    let source = "[package]\nname = \"jig-domain-accounts\"\n[dependencies]\njig-domain-fleet.workspace = true\n";
    let manifest = parse_manifest(PathBuf::from("accounts/Cargo.toml"), source);
    assert_eq!(core_breaches(&[manifest]), ["accounts/Cargo.toml: jig-domain-fleet"]);
}

#[test]
fn the_core_vocabulary_cannot_depend_on_the_core() {
    let source = "[package]\nname = \"jig-domain-core-vocabulary\"\n[dependencies]\njig-domain-core.workspace = true\njig-domain-tasks.workspace = true\n";
    let manifest = parse_manifest(PathBuf::from("vocabulary/Cargo.toml"), source);
    assert_eq!(core_breaches(&[manifest]), ["vocabulary/Cargo.toml: jig-domain-core"]);
}

#[test]
fn the_contract_cannot_depend_on_a_core_child() {
    let source = "[package]\nname = \"jig-domain-contract\"\n[dependencies]\njig-domain-tasks.workspace = true\nskein-lib.workspace = true\n";
    let manifest = parse_manifest(PathBuf::from("contract/Cargo.toml"), source);
    assert_eq!(core_breaches(&[manifest]), ["contract/Cargo.toml: jig-domain-tasks"]);
}
