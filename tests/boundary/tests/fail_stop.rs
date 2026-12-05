//! Fixtures for installing the fail-stop hook before doing any work.

use serde_json::Value;

use fabrig_boundary::cli::Exception;
use fabrig_boundary::fail_stop::{Binary, binaries, breaches, installs_first};

#[test]
fn a_main_that_does_anything_first_is_a_breach() {
    for source in [
        "fn other() {}",
        "fn main() {}",
        "fn main() { let x = 1; skein_fail_stop::install(); }",
        "fn other() { skein_fail_stop::install(); } fn main() {}",
        "fn main() { skein_fail_stop::install(); } fn main() {}",
        "fn main() { /* comment */ skein_fail_stop::install(); }",
        "fn main() { useful(); skein_fail_stop::install(); }",
        "fn main() { constant(); skein_fail_stop::install(); }",
        "fn main() { skein_shell::helper::dispatch(); }",
        "fn main() { useful(); skein_shell::helper::dispatch(); skein_fail_stop::install(); }",
        "fn main() { skein_shell::helper::dispatch(); skein_shell::helper::dispatch(); skein_fail_stop::install(); }",
        "fn main() { skein_shell::helper::dispatch(); useful(); skein_fail_stop::install(); }",
        "fn main() { use x }",
        "fn main () { skein_fail_stop::install(); }",
        "xfn main() { skein_fail_stop::install(); }",
        "_fn main() { skein_fail_stop::install(); }",
        "éfn main() { skein_fail_stop::install(); }",
        "fn main()",
        "// fn main() {}\nfn main() { skein_fail_stop::install(); }",
    ] {
        assert!(!installs_first(source), "{source}");
    }
}

#[test]
fn only_startup_items_and_helper_dispatch_may_come_first() {
    for source in [
        "fn main() { skein_fail_stop::install(); }",
        "fn main() { skein_shell::helper::dispatch(); skein_fail_stop::install(); }",
        "fn main() -> ExitCode { skein_fail_stop::install(); }",
        "fn main() { use\n crate::{\n A, B\n }; skein_fail_stop::install(); }",
        "fn main() { const X: u8 = 1; skein_fail_stop::install(); }",
        "fn main() { // comment\n use x; // another\n const X: u8 = 1;\n skein_fail_stop::install(); }",
        "fn main() { skein_fail_stop::install(); } fn main() { skein_fail_stop::install(); }",
        "fn main() {\u{1c}\u{85}skein_fail_stop::install(); }",
        "fn main() { // skein_fail_stop::install();\n}",
        "fn main() { // use x\nanything; skein_fail_stop::install(); }",
        "fn main() // fn main()\n { skein_fail_stop::install(); }",
    ] {
        assert!(installs_first(source), "{source}");
    }
}

fn fixture() -> Vec<Binary> {
    vec![
        Binary { package: "fixture-a".to_owned(), name: "first".to_owned(), path: "skein/a/other.rs".to_owned() },
        Binary { package: "fixture-a".to_owned(), name: "second".to_owned(), path: "shared/main.rs".to_owned() },
        Binary { package: "fixture-b".to_owned(), name: "third".to_owned(), path: "shared/main.rs".to_owned() },
    ]
}

#[test]
fn a_breach_names_the_package_the_binary_and_the_path() {
    assert_eq!(
        breaches(&fixture(), &[], |_| Ok("fn main() {}")),
        [
            "fixture-a first: skein/a/other.rs: main does not install skein_fail_stop's hook first",
            "fixture-a second: shared/main.rs: main does not install skein_fail_stop's hook first",
            "fixture-b third: shared/main.rs: main does not install skein_fail_stop's hook first",
        ]
    );
}

#[test]
fn a_source_the_check_cannot_read_fails_it() {
    assert_eq!(
        breaches(&fixture(), &[], |_| Err("unreadable".to_owned())),
        [
            "fixture-a first: skein/a/other.rs: cannot read source: unreadable",
            "fixture-a second: shared/main.rs: cannot read source: unreadable",
            "fixture-b third: shared/main.rs: cannot read source: unreadable",
        ]
    );
}

#[test]
fn an_exception_matches_the_package_and_binary_regardless_of_the_breach() {
    let mut binaries = fixture();
    binaries.push(Binary {
        package: "fixture-b".to_owned(),
        name: "first".to_owned(),
        path: "skein/a/other.rs".to_owned(),
    });
    let exceptions = [Exception { what: "fixture-a first", until: "never: a fuzz target" }];
    for result in [Ok("#![no_main]"), Err("unreadable".to_owned())] {
        assert_eq!(
            breaches(&binaries, &exceptions, |binary| {
                if binary.package == "fixture-a" && binary.name == "first" {
                    result.clone()
                } else {
                    Ok("fn main() {}")
                }
            }),
            [
                "fixture-a second: shared/main.rs: main does not install skein_fail_stop's hook first",
                "fixture-b third: shared/main.rs: main does not install skein_fail_stop's hook first",
                "fixture-b first: skein/a/other.rs: main does not install skein_fail_stop's hook first",
            ]
        );
    }
}

#[test]
fn an_exception_that_matches_no_breach_must_be_removed() {
    for what in ["fixture-a first", "fixture-a nosuch"] {
        let exceptions = [Exception { what, until: "fixture's round" }];
        assert_eq!(
            breaches(&fixture(), &exceptions, |_| Ok("fn main() { skein_fail_stop::install(); }")),
            [format!("fail-stop: {what} (until fixture's round): remove it: the check's exceptions only shrink")]
        );
    }
}

#[test]
fn a_fuzz_target_exception_requires_its_breach() {
    let binaries = fixture();
    let exceptions = [Exception { what: "fixture-a first", until: "never: a fuzz target" }];
    assert_eq!(
        breaches(&binaries, &exceptions, |binary| {
            if binary.name == "first" { Ok("#![no_main]") } else { Ok("fn main() { skein_fail_stop::install(); }") }
        }),
        Vec::<String>::new()
    );
    assert_eq!(
        breaches(&binaries, &exceptions, |_| Ok("fn main() { skein_fail_stop::install(); }")),
        ["fail-stop: fixture-a first (until never: a fuzz target): remove it: the check's exceptions only shrink"]
    );
}

fn metadata_fixture() -> Value {
    serde_json::json!({
        "workspace_root": "/workspace",
        "packages": [
            { "name": "fixture-a", "targets": [
                { "name": "library", "kind": ["lib"], "src_path": "/workspace/skein/a/src/lib.rs" },
                { "name": "first", "kind": ["bin"], "src_path": "/workspace/skein/a/../a/other.rs" },
                { "name": "second", "kind": ["example", "bin"], "src_path": "/workspace/shared/main.rs" }
            ] },
            { "name": "fixture-b", "targets": [
                { "name": "third", "kind": ["bin"], "src_path": "/workspace/shared/main.rs" }
            ] }
        ]
    })
}

#[test]
fn metadata_lists_binaries_in_order_including_shared_and_nonstandard_paths() {
    assert_eq!(binaries(&metadata_fixture().to_string()).expect("the fixture reads"), fixture());
}

#[test]
fn metadata_the_check_does_not_read_fails_it() {
    let mut cases = vec![("not JSON".to_owned(), "metadata:")];
    for (pointer, replacement, why) in [
        ("/workspace_root", Value::Null, "no workspace_root string"),
        ("/workspace_root", Value::from("relative"), "workspace_root is not absolute"),
        ("", serde_json::json!({ "workspace_root": "/workspace" }), "no packages array"),
        ("/packages", Value::Null, "no packages array"),
        ("/packages/0", Value::Null, "no package name string"),
        ("/packages/0", serde_json::json!({ "name": "fixture-a" }), "fixture-a: no targets array"),
        ("/packages/0/targets", Value::Null, "fixture-a: no targets array"),
        ("/packages/0/targets/0", Value::Null, "fixture-a: no target name string"),
        ("/packages/0/targets/0", serde_json::json!({ "name": "library" }), "fixture-a library: no kind array"),
        ("/packages/0/targets/0/kind", Value::Null, "fixture-a library: no kind array"),
        ("/packages/0/targets/0/kind/0", Value::Null, "fixture-a library: a kind is not a string"),
        ("/packages/0/targets/0/src_path", Value::Null, "fixture-a library: no src_path string"),
        ("/packages/0/targets/1/src_path", Value::from("/elsewhere/main.rs"), "outside workspace_root"),
        ("/packages/0/targets/1/src_path", Value::from("/workspace/../main.rs"), "not a source within workspace_root"),
    ] {
        let mut metadata = metadata_fixture();
        *metadata.pointer_mut(pointer).expect("the fixture has the field") = replacement;
        cases.push((metadata.to_string(), why));
    }
    for (source, why) in cases {
        let failure = binaries(&source).expect_err("the metadata fails");
        assert!(failure.contains(why), "{source}: {failure}");
    }
}
