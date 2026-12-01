use crate::{
    names::engine_core_read,
    tree::test_access::{breaches, engine_surface_breaches},
};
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

#[test]
fn a_public_engine_method_other_than_new_is_refused() {
    let source = r#"
        impl Engine {
            pub fn read(&self) {}
        }
        impl crate::engine::Engine {
            #[cfg(any(test, feature = "production"))]
            pub const fn still_public(&self) {}
        }
    "#;
    assert_eq!(
        engine_surface_breaches(Path::new("engine.rs"), source),
        ["engine.rs: public Engine method `read`", "engine.rs: public Engine method `still_public`"],
    );
}

#[test]
fn a_public_engine_field_is_refused() {
    assert_eq!(
        engine_surface_breaches(Path::new("engine.rs"), "pub struct Engine { pub core: Core }"),
        ["engine.rs: public Engine field `core`"],
    );
}

#[test]
fn construction_and_test_only_access_keep_the_engine_surface_closed() {
    let source = r#"
        pub struct Engine { pub(crate) core: Core }
        impl Engine {
            pub fn new() -> Self { todo!() }
            pub(crate) fn internal(&self) {}
            #[cfg(test)]
            pub fn fixture(&self) {}
        }
        #[cfg(any(test, feature = "test-access"))]
        impl Engine {
            pub fn fixture_with_gate(&self) {}
        }
        #[cfg(feature = "test-access")]
        pub mod test_access {
            pub fn core(engine: &super::Engine) -> &super::Core { &engine.core }
        }
        pub fn step(engine: &mut Engine) {}
        impl Other {
            pub fn read(&self) {}
        }
    "#;
    assert_eq!(engine_surface_breaches(Path::new("engine.rs"), source), [] as [String; 0]);
}
