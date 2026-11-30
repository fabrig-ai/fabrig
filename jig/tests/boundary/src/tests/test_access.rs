use crate::{names::engine_core_read, tree::test_access::breaches};
use std::path::Path;

#[test]
fn production_cannot_enable_test_access() {
    let production = "fixture/crates/sample/Cargo.toml";
    for (path, source, finding) in [
        (
            production,
            "[dependencies]\njig-domain-core = { workspace = true, features = ['test-access'] }\n",
            "dependency jig-domain-core enables test-access",
        ),
        (
            production,
            "[dependencies.core]\npackage = 'jig-domain-core'\nfeatures = ['test-access']\n",
            "dependency core enables test-access",
        ),
        (production, "[features]\nextra = ['core?/test-access']\n", "feature extra enables core?/test-access"),
        (
            production,
            "[features]\ndefault = ['test-access']\ntest-access = ['jig-domain-core/test-access']\n",
            "feature default enables test-access",
        ),
        (
            production,
            "[target.'cfg(unix)'.build-dependencies.core]\nfeatures = ['test-access']\n",
            "dependency core enables test-access",
        ),
        (
            "Cargo.toml",
            "[workspace.dependencies]\njig-domain-core = { path = 'core', features = ['test-access'] }\n",
            "dependency jig-domain-core enables test-access",
        ),
    ] {
        let manifest = source.parse().expect("fixture manifest");
        assert_eq!(breaches(Path::new(path), &manifest), [format!("{path}: {finding}")]);
    }
}

#[test]
fn test_only_gate_is_allowed_without_production_activation() {
    for (path, source) in [
        (
            "fixture/crates/sample/Cargo.toml",
            "[dev-dependencies]\njig-domain-core = { workspace = true, features = ['test-access'] }\n",
        ),
        ("fixture/crates/sample/Cargo.toml", "[features]\ntest-access = ['jig-domain-core/test-access']\n"),
        (
            "fixture/tests/world/Cargo.toml",
            "[dependencies]\njig-domain-core = { workspace = true, features = ['test-access'] }\n",
        ),
        ("fixture/testing/kit/Cargo.toml", "[features]\ndefault = ['jig-domain-core/test-access']\n"),
    ] {
        let manifest = source.parse().expect("fixture manifest");
        assert!(breaches(Path::new(path), &manifest).is_empty(), "{path}: {source}");
    }
}

#[test]
fn a_core_read_is_refused_by_path_or_method_call() {
    for (source, line) in [
        ("let read = engine::Engine /* path */ :: core;", Some(1)),
        ("fn read(engine: &Engine) -> &Core {\n    engine.\n        r#core(/* no arguments */)\n}", Some(2)),
        ("// Engine::core\nconst EXAMPLE: &str = r#\"engine.core()\"#;", None),
        ("engine.core_facts();", None),
    ] {
        assert_eq!(engine_core_read(source), line, "{source}");
    }
}
