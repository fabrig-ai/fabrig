//! Fixtures for dependency direction and restricted packages.

use fabrig_boundary::direction::{Member, breaches, package_breaches, read, step_dependency_breaches};
use serde_json::{Value, json};

fn step_metadata(extra_dependency: Option<Value>) -> String {
    let kit = ["jig-boundary", "skein-codec", "skein-codegen", "skein-scratch", "skein-shell"];
    let product = json!({"name": "temper-x", "path": "/workspace/temper-x", "kind": null, "target": null});
    let mut dependencies = kit
        .iter()
        .map(|name| json!({"name": name, "path": format!("/workspace/{name}"), "kind": null, "target": null}))
        .collect::<Vec<_>>();
    // Third-party dependencies may include a registry crate with a member's name.
    dependencies.push(json!({"name": "serde_json", "path": null, "kind": null, "target": null}));
    dependencies.push(json!({"name": "temper-x", "path": null, "kind": null, "target": null}));
    dependencies.extend(extra_dependency);

    let members = ["fabrig-boundary", "temper-x"].into_iter().chain(kit).collect::<Vec<_>>();
    let packages = members.iter().map(|name| {
        let dependencies = match *name {
            "fabrig-boundary" => dependencies.clone(),
            "skein-codegen" => vec![product.clone()],
            _ => Vec::new(),
        };
        json!({"id": name, "name": name, "manifest_path": format!("/workspace/{name}/Cargo.toml"), "dependencies": dependencies})
    }).collect::<Vec<_>>();
    json!({"workspace_members": members, "packages": packages}).to_string()
}

#[test]
fn the_step_may_name_only_kit_members_directly() {
    let allowed = step_metadata(None);
    assert_eq!(step_dependency_breaches(&allowed).expect("allowed metadata reads"), Vec::<String>::new());

    for (kind, target) in [(None, None), (Some("dev"), None), (Some("build"), Some("cfg(windows)"))] {
        let metadata = step_metadata(Some(json!({
            "name": "temper-x", "rename": "alias", "path": "/workspace/temper-x", "kind": kind, "target": target
        })));
        assert_eq!(
            step_dependency_breaches(&metadata).expect("disallowed metadata reads"),
            ["fabrig-boundary depends on temper-x, outside its kit (tools/repository-step/design.md, 3)"],
        );
    }
}

const ROOT: &str = r#"
[workspace]
members = [
    "skein/a",
    "smith/b",
    "jig/c",
    "temper/d",
    "tests/e",
    "hearth/f",
]

[workspace.dependencies]
skein-a = { path = "skein/a" }
smith-b = { path = "smith/b" }
jig-c = { path = "jig/c" }
renamed = { package = "temper-d", path = "temper/d" }
hearth-f = { path = "hearth/f" }
"#;

fn fixture(manifests: &[(&str, &str)]) -> Result<Vec<Member>, String> {
    read(ROOT, |directory| {
        manifests
            .iter()
            .find(|(at, _)| *at == directory)
            .map(|(_, source)| (*source).to_owned())
            .ok_or_else(|| format!("{directory}: no manifest"))
    })
}

#[test]
fn a_dependency_on_a_later_tree_is_a_breach_in_any_table() {
    let members = fixture(&[
        ("skein/a", "[package]\nname = \"skein-a\"\n[dev-dependencies]\nsmith-b.workspace = true\n"),
        (
            "smith/b",
            "[package]\nname = \"smith-b\"\n[dependencies]\nskein-a.workspace = true\n\
             [target.'cfg(unix)'.dependencies]\njig-c = { workspace = true, features = [\"x\"] }\n",
        ),
        ("jig/c", "[package]\nname = \"jig-c\"\n[build-dependencies]\nrenamed.workspace = true\n"),
        (
            "temper/d",
            "[package]\nname = \"temper-d\"\n[dependencies]\njig-c.workspace = true\n\
             own = { path = \"../../skein/a\", package = \"skein-a\" }\n",
        ),
        ("tests/e", "[package]\nname = \"e\"\n[dependencies]\nrenamed.workspace = true\n"),
        ("hearth/f", "[package]\nname = \"hearth-f\"\n"),
    ])
    .expect("the fixture reads");
    assert_eq!(
        breaches(&members),
        [
            "skein-a (skein/a) depends on smith-b, a smith package",
            "smith-b (smith/b) depends on jig-c, a jig package",
            "jig-c (jig/c) depends on temper-d, a temper package",
        ]
    );
}

#[test]
fn hearth_names_skein_alone_and_nothing_names_hearth() {
    let members = fixture(&[
        ("skein/a", "[package]\nname = \"skein-a\"\n[dependencies]\nhearth-f.workspace = true\n"),
        ("smith/b", "[package]\nname = \"smith-b\"\n[dependencies]\nhearth-f.workspace = true\n"),
        ("jig/c", "[package]\nname = \"jig-c\"\n[dependencies]\nhearth-f.workspace = true\n"),
        ("temper/d", "[package]\nname = \"temper-d\"\n[dependencies]\nhearth-f.workspace = true\n"),
        ("tests/e", "[package]\nname = \"e\"\n"),
        (
            "hearth/f",
            "[package]\nname = \"hearth-f\"\n[dependencies]\nskein-a.workspace = true\n\
             smith-b.workspace = true\njig-c.workspace = true\nrenamed.workspace = true\n",
        ),
    ])
    .expect("the fixture reads");
    assert_eq!(
        breaches(&members),
        [
            "skein-a (skein/a) depends on hearth-f, a hearth package",
            "smith-b (smith/b) depends on hearth-f, a hearth package",
            "jig-c (jig/c) depends on hearth-f, a hearth package",
            "temper-d (temper/d) depends on hearth-f, a hearth package",
            "hearth-f (hearth/f) depends on smith-b, a smith package",
            "hearth-f (hearth/f) depends on jig-c, a jig package",
            "hearth-f (hearth/f) depends on temper-d, a temper package",
        ]
    );
}

const VERSION_ROOT: &str = r#"
[workspace]
members = [
    "temper/d",
    "tests/e",
    "temper/crates/temper-version",
    "temper/bin/tool",
    "temper/binary",
]

[workspace.dependencies]
temper-version = { path = "temper/crates/temper-version" }
renamed = { package = "temper-version", path = "temper/crates/temper-version" }
"#;

#[test]
fn a_restricted_dependency_is_a_breach_in_any_table() {
    let breach = "temper-d (temper/d) depends on temper-version, which only a package under temper/bin/ may name";
    for (directory, dependency, expected) in [
        ("temper/d", "[dependencies]\ntemper-version.workspace = true\n", Some(breach)),
        ("temper/d", "[dev-dependencies]\ntemper-version.workspace = true\n", Some(breach)),
        ("temper/d", "[build-dependencies]\ntemper-version.workspace = true\n", Some(breach)),
        ("temper/d", "[target.'cfg(unix)'.dependencies]\ntemper-version.workspace = true\n", Some(breach)),
        (
            "tests/e",
            "[dependencies]\ntemper-version.workspace = true\n",
            Some("e (tests/e) depends on temper-version, which only a package under temper/bin/ may name"),
        ),
        ("temper/d", "[dependencies]\nrenamed.workspace = true\n", Some(breach)),
        (
            "temper/d",
            "[dependencies]\nidentity = { package = \"temper-version\", path = \"../crates/temper-version\" }\n",
            Some(breach),
        ),
        (
            "temper/d",
            "[dependencies]\ntemper-version.workspace = true\n[dev-dependencies]\nrenamed.workspace = true\n",
            Some(breach),
        ),
        ("temper/bin/tool", "[dependencies]\ntemper-version.workspace = true\n", None),
        (
            "temper/binary",
            "[dependencies]\ntemper-version.workspace = true\n",
            Some("binary (temper/binary) depends on temper-version, which only a package under temper/bin/ may name"),
        ),
        ("temper/d", "", None),
    ] {
        let manifests = [
            ("temper/d", "[package]\nname = \"temper-d\"\n"),
            ("tests/e", "[package]\nname = \"e\"\n"),
            ("temper/crates/temper-version", "[package]\nname = \"temper-version\"\n"),
            ("temper/bin/tool", "[package]\nname = \"tool\"\n"),
            ("temper/binary", "[package]\nname = \"binary\"\n"),
        ];
        let members = read(VERSION_ROOT, |at| {
            manifests
                .iter()
                .find(|(directory, _)| *directory == at)
                .map(|(_, source)| format!("{source}{}", if at == directory { dependency } else { "" }))
                .ok_or_else(|| format!("{at}: no manifest"))
        })
        .expect("the fixture reads");
        assert_eq!(package_breaches(&members), expected.into_iter().collect::<Vec<_>>(), "{directory}: {dependency}");
    }
}

#[test]
fn a_line_the_check_does_not_read_fails_it() {
    for (source, why) in [
        ("[package]\nname = \"skein-a\"\n[dependencies]\nsmith-b.version = \"1\"\n", "does not read"),
        ("[package]\nname = \"skein-a\"\n[dependencies]\nfeatures = [\n\"x\",\n]\n", "does not read"),
        ("[package]\nname = \"skein-a\"\n[dependencies.smith-b]\nworkspace = true\n", "does not read"),
        ("[package]\nname = \"skein-a\"\n[dependencies]\nunknown.workspace = true\n", "not a workspace dependency"),
        ("[dependencies]\nskein-a.workspace = true\n", "no package name"),
    ] {
        let members = [
            ("skein/a", source),
            ("smith/b", "[package]\nname = \"smith-b\"\n"),
            ("jig/c", "[package]\nname = \"jig-c\"\n"),
            ("temper/d", "[package]\nname = \"temper-d\"\n"),
            ("tests/e", "[package]\nname = \"e\"\n"),
            ("hearth/f", "[package]\nname = \"hearth-f\"\n"),
        ];
        let failure = fixture(&members).expect_err("the fixture fails");
        assert!(failure.contains(why), "{source:?}: {failure}");
    }
}
