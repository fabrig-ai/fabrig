//! The repository step's temper checks (tools/repository-step/design.md, 2).

use std::fs;

use fabrig_boundary::codecs::dependency_prefix_findings;
use jig_protocol_config as config;
use skein_forge::forgejo::pin::Platform;
use skein_scratch::paths;
use temper_engine_domain_forge_vocabulary::settings::agents::PROFILE_FIGURES;
use temper_engine_service_stock::stock;
use temper_fetch::{
    claude_code::{self, Libc},
    fetch,
};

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
fn fabrig_overlay_fixtures_match_the_deployment_set() {
    let root = paths::workspace().join("temper");
    let deployment = root.join("docs/charters/fabrig");
    let fixtures = root.join("crates/temper-service/src/tests/fixtures/fabrig_overlay");
    for name in ["common.md", "goal.md", "designer.md", "coordinator.md", "implementer.md"] {
        let source = fs::read(deployment.join(name)).unwrap_or_else(|why| panic!("deployment overlay {name}: {why}"));
        let fixture = fs::read(fixtures.join(name)).unwrap_or_else(|why| panic!("overlay fixture {name}: {why}"));
        assert!(fixture == source, "update {name} in {} to match {}", fixtures.display(), deployment.display());
    }
}

#[test]
fn reference_coding_run_matches_stock() {
    let init = temper_config_shell::init_document(false);
    let limits = config::DocumentLimits { bytes: 1_048_576, tokens: 16_384, depth: 32 };
    let document = config::document(&init, &limits).expect("parse the init document");
    let engine_at = config::read::Object::new(&document, 0)
        .expect("init document is an object")
        .member(&document, b"engine")
        .expect("init engine member");
    let engine = temper_engine_service_startup::startup::engine(&document, engine_at, &config::Directories::working())
        .expect("read the stock init engine");
    let stock = stock::with_models(engine.llm.models, engine.limits.core.tasks.result_bytes);
    let coding = &stock.charters.iter().find(|charter| charter.number == 2).expect("coding charter 2").policy;
    let root = skein_scratch::paths::workspace();
    let reference = fs::read_to_string(root.join("temper/docs/design/draft/reference-code-production.md"))
        .expect("read the reference code production draft");
    let configuration = reference.split_once("## 14. Configuration\n").expect("reference configuration").1;
    let row = configuration
        .split("\n## ")
        .next()
        .expect("configuration section")
        .lines()
        .find(|line| line.starts_with("| the coding agent's charter |"))
        .expect("reference coding-charter row");
    let run = format!(
        "retain the stock run: {} turns and {} s, with a reserve of {} turn and {} s",
        coding.turns,
        coding.time.as_nanos() / 1_000_000_000,
        coding.reserve_turns,
        coding.reserve_time.as_nanos() / 1_000_000_000,
    );
    assert!(row.replace(',', "").contains(&run.replace(',', "")), "coding charter must {run}; documented row: {row}");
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
fn profile_figure_names_follow_smiths_integer_overrides() {
    let root = paths::workspace();
    let document = fs::read_to_string(root.join("smith/crates/smith-agent-document/src/config/document.rs"))
        .expect("read smith's override declarations");
    let mut expected = Vec::new();
    for (group, record) in [("declared", "DeclaredOverrides"), ("policy", "PolicyOverrides")] {
        let body = document.split_once(&format!("struct {record} {{")).expect(record).1;
        let (body, _) = body.split_once('}').expect("end of override declaration");
        for line in body.lines() {
            if let Some(line) = line.trim().strip_prefix("pub(super) ") {
                let (name, ty) = line.split_once(": ").expect("override field and type");
                let maximum = match ty {
                    "Option<u32>," => u64::from(u32::MAX),
                    "Option<u64>," => u64::MAX,
                    _ => continue,
                };
                expected.push((format!("{group}.{name}"), maximum));
            }
        }
    }
    let mut actual: Vec<_> = PROFILE_FIGURES
        .iter()
        .map(|&(name, maximum)| (String::from_utf8(name.to_vec()).expect("UTF-8 profile name"), maximum))
        .collect();
    actual.sort_unstable();
    expected.sort_unstable();
    assert_eq!(actual, expected);
}

#[test]
fn every_build_is_pinned_to_the_design_table() {
    let root = paths::workspace();
    let design = fs::read_to_string(root.join("temper/docs/design/protocol/setup/owned.md"))
        .expect("read Claude Code pin table");
    assert!(design.contains(&format!("**The pin:** `VERSION` `{}`", claude_code::VERSION)));
    for (platform, arch, libc, name) in [
        (Platform::Linux, "x86_64", Libc::Gnu, "linux-x64"),
        (Platform::Linux, "aarch64", Libc::Gnu, "linux-arm64"),
        (Platform::Linux, "x86_64", Libc::Musl, "linux-x64-musl"),
        (Platform::Linux, "aarch64", Libc::Musl, "linux-arm64-musl"),
        (Platform::Macos, "aarch64", Libc::Gnu, "darwin-arm64"),
        (Platform::Macos, "x86_64", Libc::Gnu, "darwin-x64"),
        (Platform::Macos, "aarch64", Libc::Musl, "darwin-arm64"),
        (Platform::Macos, "x86_64", Libc::Musl, "darwin-x64"),
    ] {
        let build = claude_code::build(platform, arch, libc).expect("supported Claude Code build");
        let row = design.lines().find(|line| line.contains(&format!("| `{name}` |"))).expect(name);
        let columns: Vec<_> = row.split('|').map(str::trim).collect();
        assert_eq!(fetch::hex(&build.digest).as_ref(), columns[2].trim_matches('`').as_bytes(), "{name} digest");
        assert_eq!(build.bytes, columns[3].replace(',', "").parse::<u64>().expect("byte count"), "{name} size");
    }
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
