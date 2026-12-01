//! Every test binary's layer, by rule or by table (tools/tiers/layers.md, 7).

use fabrig_boundary::layers::{findings, path_reader_findings};

fn fixture(manifest: &str, name: &str, kinds: &[&str], test: bool) -> String {
    serde_json::json!({
        "workspace_root": "/workspace", "workspace_members": ["demo"],
        "packages": [{
            "id": "demo", "name": "demo", "manifest_path": format!("/workspace/{manifest}/Cargo.toml"),
            "targets": [{"name": name, "kind": kinds, "test": test, "src_path": "/workspace/source.rs"}]
        }]
    })
    .to_string()
}

#[test]
fn path_readers_must_name_built_libraries_or_integration_tests() {
    let declarations =
        "# missing\r\n\r\none/** missing # demo::ignored\u{85}two/**\tdemo::world demo::gone\nthree/**\n";
    let integration = fixture("skein/crates/demo", "world", &["test"], true);
    assert_eq!(
        path_reader_findings(&integration, declarations).expect("fixture metadata reads"),
        [
            ".config/gate/read-by-tests.txt:3: missing names no test binary",
            ".config/gate/read-by-tests.txt:4: demo::gone names no test binary",
        ],
    );
    assert_eq!(
        path_reader_findings(&integration, "input\x1fdemo::world#comment").expect("fixture metadata reads"),
        Vec::<String>::new(),
    );

    let library = fixture("skein/crates/demo", "demo", &["rlib", "cdylib"], true);
    assert_eq!(path_reader_findings(&library, "input demo").expect("fixture metadata reads"), Vec::<String>::new(),);
    for (name, kind, test, binary) in
        [("demo", "lib", false, "demo"), ("world", "test", false, "demo::world"), ("world", "bin", true, "demo::world")]
    {
        let metadata = fixture("skein/crates/demo", name, &[kind], test);
        assert_eq!(
            path_reader_findings(&metadata, &format!("input {binary}")).expect("fixture metadata reads"),
            [format!(".config/gate/read-by-tests.txt:1: {binary} names no test binary")],
        );
    }
}

#[test]
fn rules_on_fixtures() {
    let world = fixture("skein/crates/demo", "world", &["test"], true);
    let library = fixture("skein/crates/demo", "demo", &["rlib", "cdylib"], true);
    let binary = fixture("skein/crates/demo", "x", &["bin"], true);
    let repository = fixture("tests/demo", "world", &["test"], true);
    let example = fixture("skein/crates/demo", "x", &["example"], true);
    let bench = fixture("skein/crates/demo", "x", &["bench"], true);
    let disabled = fixture("skein/crates/demo", "world", &["test"], false);
    let two = serde_json::json!({
        "workspace_root": "/workspace", "workspace_members": ["demo", "another"],
        "packages": [
            {"id": "demo", "name": "demo", "manifest_path": "/workspace/skein/crates/demo/Cargo.toml",
             "targets": [{"name": "world", "kind": ["test"], "test": true, "src_path": "/workspace/source.rs"}]},
            {"id": "another", "name": "another", "manifest_path": "/workspace/jig/crates/another/Cargo.toml",
             "targets": [{"name": "world", "kind": ["test"], "test": true, "src_path": "/workspace/other.rs"}]}
        ]
    })
    .to_string();
    for (metadata, table, expected) in [
        (&two, "", vec!["another::world: missing line under [jig]", "demo::world: missing line under [skein]"]),
        (&world, "[skein]\n", vec!["demo::world: missing line under [skein]"]),
        (&world, "", vec!["demo::world: missing line under [skein]"]),
        (&world, "[skein]\n\"demo::world\" = 'domain'", vec![]),
        (&world, "[skein]\n\"demo::world\" = 'worlds'", vec!["[skein] demo::world: unknown layer worlds"]),
        (&world, "[jig]\n\"demo::world\" = 'domain'", vec!["[jig] demo::world: belongs under [skein]"]),
        (
            &world,
            "[skein]\n\"demo::gone\" = 'domain'",
            vec!["[skein] demo::gone: no test binary in the workspace", "demo::world: missing line under [skein]"],
        ),
        (&library, "", vec![]),
        (&library, "[skein]\ndemo = 'step'", vec!["[skein] demo: placed by rule; remove the line"]),
        (&binary, "", vec![]),
        (&binary, "[skein]\n\"demo::bin/x\" = 'step'", vec!["[skein] demo::bin/x: placed by rule; remove the line"]),
        (&repository, "", vec![]),
        (
            &repository,
            "[skein]\n\"demo::world\" = 'step'",
            vec!["[skein] demo::world: placed by rule; remove the line"],
        ),
        (&disabled, "", vec![]),
        (
            &disabled,
            "[skein]\n\"demo::world\" = 'domain'",
            vec!["[skein] demo::world: no test binary in the workspace"],
        ),
        (&example, "[skein]\n\"demo::example/x\" = 'domain'", vec![]),
        (&example, "", vec!["demo::example/x: missing line under [skein]"]),
        (&bench, "[skein]\n\"demo::bench/x\" = 'domain'", vec![]),
        (&fixture("skein/tests/demo", "world", &["test"], true), "", vec!["demo::world: missing line under [skein]"]),
        (&library, "[other]", vec!["[other]: not a tree table"]),
        (&world, "[other]\n\"demo::world\" = 'domain'", vec!["[other]: not a tree table"]),
        (&library, "extra = 7", vec!["extra: expected a tree table; only layers and tree tables belong at the top"]),
        (&library, "skein = 7", vec!["skein: expected a tree table; only layers and tree tables belong at the top"]),
        (&world, "[skein]\n\"demo::world\" = 7", vec!["[skein] demo::world: layer must be a string"]),
    ] {
        let table = format!("layers = ['step', 'domain']\n{table}");
        assert_eq!(
            findings(metadata, &table, "", "").expect("fixture metadata reads"),
            expected,
            "{metadata}\n{table}"
        );
    }
    for (metadata, table, expected) in [
        (&library, "", vec!["layers: expected a list of layer names"]),
        (&library, "layers = 'step'", vec!["layers: expected a list of layer names"]),
        (&library, "layers = ['step', 'step']", vec!["layers: repeated name step"]),
        (&library, "layers = ['domain']", vec!["layers: missing step"]),
        (&library, "layers = []", vec!["layers: missing step"]),
        (&library, "layers = ['step', 7]", vec!["layers: every name must be a string"]),
        (&world, "layers = ['step', 'custom']\n[skein]\n\"demo::world\" = 'custom'", vec![]),
        (
            &world,
            "layers = ['domain']\n[jig]\n\"demo::world\" = 'worlds'",
            vec![
                "[jig] demo::world: belongs under [skein]",
                "[jig] demo::world: unknown layer worlds",
                "layers: missing step",
            ],
        ),
    ] {
        assert_eq!(findings(metadata, table, "", "").expect("fixture metadata reads"), expected, "{table}");
    }
}

#[test]
fn real_pair_rules_on_fixtures() {
    let world = fixture("skein/crates/demo", "world", &["test"], true);
    let real = "layers = ['step', 'real-loop', 'end-to-end']\n[skein]\n\"demo::world\" = 'real-loop'";
    let end_to_end = "layers = ['step', 'real-loop', 'end-to-end']\n[skein]\n\"demo::world\" = 'end-to-end'";
    let profile = "[profile.real-skein]\ndefault-filter = 'binary_id(=demo::world)'";
    let packages = "real-skein = ['demo']";
    for (table, config, expected) in [
        (real, profile, vec![]),
        (end_to_end, profile, vec![]),
        (end_to_end, "", vec!["skein: missing [profile.real-skein]"]),
        (
            real,
            "[profile.real-skein]\ndefault-filter = 'all()'",
            vec!["skein: [profile.real-skein] missing binary_id(=demo::world)"],
        ),
        (
            real,
            "[profile.real-skein]\ndefault-filter = 'binary_id(=demo::world) | binary_id(=extra::world)'",
            vec!["skein: [profile.real-skein] names extra::world, not a real-loop or end-to-end line"],
        ),
        (real, "", vec!["skein: missing [profile.real-skein]"]),
        (
            "layers = ['step', 'domain']\n[skein]\n\"demo::world\" = 'domain'",
            profile,
            vec!["skein: [profile.real-skein] has no real-loop or end-to-end lines"],
        ),
    ] {
        assert_eq!(
            findings(&world, table, config, packages).expect("fixture texts read"),
            expected,
            "{table}\n{config}"
        );
    }
    let browser = "layers = ['step', 'end-to-end']\n[skein]\n\"demo::world\" = 'end-to-end'\n\
                   \"view::browser_pages\" = 'end-to-end'";
    let both = "[profile.real-skein]\ndefault-filter = 'binary_id(=demo::world) | binary_id(=view::browser_pages)'";
    for (packages, expected) in [
        (packages, vec![]),
        (
            "real-skein = ['demo', 'view']",
            vec!["tools/tiers/packages.toml: real-skein lists view, which builds no binary it runs"],
        ),
        ("real-skein = []", vec!["tools/tiers/packages.toml: real-skein lacks demo, which builds demo::world"]),
        ("", vec!["tools/tiers/packages.toml: no real-skein list"]),
    ] {
        let found = findings(&world, browser, both, packages).expect("fixture texts read");
        let found: Vec<_> = found.into_iter().filter(|finding| finding.starts_with("tools/")).collect();
        assert_eq!(found, expected, "{packages}");
    }
    let sorted = "real-skein = ['demo', 'view']\n[binaries]\nreal-skein = [{ package = 'a', bin = 'x' }, { package = 'b', bin = 'y' }]";
    let unsorted = "real-skein = ['demo', 'view']\n[binaries]\nreal-skein = [{ package = 'b', bin = 'y' }, { package = 'a', bin = 'x' }]";
    for (packages, expected) in [
        (sorted, vec![]),
        (unsorted, vec!["tools/tiers/packages.toml: [binaries] real-skein is not sorted by package then binary"]),
    ] {
        let found = findings(&world, browser, both, packages).expect("fixture texts read");
        let found: Vec<_> = found.into_iter().filter(|finding| finding.contains("[binaries]")).collect();
        assert_eq!(found, expected, "{packages}");
    }
}

const CAMPAIGN_PROFILE: &str = "[profile.campaign-temper]\ndefault-filter = 'binary_id(=demo::world)'";
const CAMPAIGN_LAYERS: &str = "layers = ['step', 'domain', 'real-loop', 'end-to-end']";
const CAMPAIGN_DOMAIN: &str = "[temper]\n\"demo::world\" = 'domain'";
const CAMPAIGN_PACKAGES: &str = "campaign-temper = ['demo']\n[binaries]\ncampaign-temper = []";
const CAMPAIGN_EMPTY_PACKAGES: &str = "campaign-temper = []\n[binaries]\ncampaign-temper = []";

#[test]
fn campaign_filters_name_only_binaries_that_replay() {
    let world = fixture("temper/crates/demo", "world", &["test"], true);
    let library = fixture("temper/crates/demo", "demo", &["lib"], true);
    let other = fixture("skein/crates/demo", "world", &["test"], true);
    // When a campaign world has a slow layer, a real pair is also required.
    let real_profile = "[profile.real-temper]\ndefault-filter = 'binary_id(=demo::world)'";
    let packages = format!("real-temper = ['demo']\n{CAMPAIGN_PACKAGES}");
    let both_profiles = format!("{CAMPAIGN_PROFILE}\n{real_profile}");
    for (metadata, lines, config, expected) in [
        (&world, CAMPAIGN_DOMAIN, CAMPAIGN_PROFILE, vec![]),
        (&library, "", "[profile.campaign-temper]\ndefault-filter = 'binary_id(=demo)'", vec![]),
        (
            &world,
            "[temper]\n\"demo::world\" = 'real-loop'",
            both_profiles.as_str(),
            vec!["temper: [profile.campaign-temper] names demo::world, at real-loop, a layer that doesn't replay"],
        ),
        (
            &world,
            "[temper]\n\"demo::world\" = 'end-to-end'",
            both_profiles.as_str(),
            vec!["temper: [profile.campaign-temper] names demo::world, at end-to-end, a layer that doesn't replay"],
        ),
        (
            &world,
            "",
            CAMPAIGN_PROFILE,
            vec![
                "demo::world: missing line under [temper]",
                "temper: [profile.campaign-temper] names demo::world, which has no layer",
            ],
        ),
        (
            &other,
            "[skein]\n\"demo::world\" = 'domain'",
            CAMPAIGN_PROFILE,
            vec!["temper: [profile.campaign-temper] names demo::world, not a test binary of temper"],
        ),
        (
            &world,
            CAMPAIGN_DOMAIN,
            "[profile.campaign-temper]\ndefault-filter = 'binary_id(=demo::gone)'",
            vec!["temper: [profile.campaign-temper] names demo::gone, not a test binary of temper"],
        ),
        (
            &world,
            CAMPAIGN_DOMAIN,
            "[profile.campaign-nosuchtree]\ndefault-filter = 'binary_id(=demo::world)'",
            vec!["nosuchtree: [profile.campaign-nosuchtree] is not a campaign of a known tree"],
        ),
    ] {
        let table = format!("{CAMPAIGN_LAYERS}\n{lines}");
        assert_eq!(
            findings(metadata, &table, config, &packages).expect("fixture texts read"),
            expected,
            "{table}\n{config}"
        );
    }
    let table = format!("{CAMPAIGN_LAYERS}\n{CAMPAIGN_DOMAIN}");
    let config = "[profile.campaign-temper]\ndefault-filter = 'all()'";
    assert_eq!(
        findings(&world, &table, config, CAMPAIGN_EMPTY_PACKAGES).expect("fixture texts read"),
        ["temper: [profile.campaign-temper] names no binary_id(=…)"]
    );
}

#[test]
fn campaign_package_lists_match_filter_ids() {
    let world = fixture("temper/crates/demo", "world", &["test"], true);
    let table = format!("{CAMPAIGN_LAYERS}\n{CAMPAIGN_DOMAIN}");
    let wrong_list = "temper: [profile.campaign-temper]: tools/tiers/packages.toml: campaign-temper list must hold exactly {\"demo\"}";
    for (packages, expected) in [
        (CAMPAIGN_PACKAGES, vec![]),
        (CAMPAIGN_EMPTY_PACKAGES, vec![wrong_list]),
        ("campaign-temper = ['demo', 'extra']\n[binaries]\ncampaign-temper = []", vec![wrong_list]),
        (
            "[binaries]\ncampaign-temper = []",
            vec!["temper: [profile.campaign-temper]: tools/tiers/packages.toml: no campaign-temper list"],
        ),
        (
            "campaign-temper = ['demo']",
            vec!["temper: [profile.campaign-temper]: tools/tiers/packages.toml: no [binaries] campaign-temper list"],
        ),
    ] {
        assert_eq!(
            findings(&world, &table, CAMPAIGN_PROFILE, packages).expect("fixture texts read"),
            expected,
            "{packages}"
        );
    }
}
