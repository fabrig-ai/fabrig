//! The repository step's temper checks (tools/repository-step/design.md, 2).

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
