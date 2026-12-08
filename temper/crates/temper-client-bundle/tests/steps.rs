//! The build script's logic on samples (client/web/bundle.md, 1), in both builds.
#[path = "../build/steps.rs"]
mod steps;

use std::ffi::OsStr;
use steps::Choice;

#[test]
fn temper_bundle_is_embed_unset_or_embed_none_for_none_and_fails_otherwise() {
    assert_eq!(steps::choice(None), Ok(Choice::Embed));
    assert_eq!(steps::choice(Some(OsStr::new("embed"))), Ok(Choice::Embed));
    assert_eq!(steps::choice(Some(OsStr::new("none"))), Ok(Choice::None));
    for value in ["", "None", "dir", "/tmp/bundle"] {
        assert_eq!(
            steps::choice(Some(OsStr::new(value))),
            Err(format!("temper-client-bundle: TEMPER_INTERNAL_BUNDLE must be embed or none, not {value}")),
            "{value:?}"
        );
    }
}

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

fn scratch() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "temper-bundle-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).expect("sample operation succeeds");
    path
}

#[test]
fn profiles_map_to_module_profile_and_output_directory() {
    for (input, expected) in [("debug", ("dev", "debug")), ("release", ("web", "web"))] {
        assert_eq!(steps::profile(input), Ok(expected));
    }
}

#[test]
fn unknown_profile_is_refused_by_name() {
    assert_eq!(steps::profile("custom"), Err("temper-client-bundle: unsupported PROFILE \"custom\"".into()));
}

#[test]
fn nearest_target_ancestor_works_with_and_without_target_triple() {
    let root = scratch();
    fs::write(root.join("CACHEDIR.TAG"), "").expect("sample operation succeeds");
    for relative in ["debug/build/pkg/out", "wasm32-unknown-unknown/debug/build/pkg/out"] {
        assert_eq!(steps::target_dir(&root.join(relative)), Some(root.clone()));
    }
    fs::remove_dir_all(root).expect("sample operation succeeds");
}

#[test]
fn missing_target_tag_returns_none() {
    let root = scratch();
    assert_eq!(steps::target_dir(&root), None);
    fs::remove_dir_all(root).expect("sample operation succeeds");
}

#[test]
fn installed_wasm_directory_is_accepted() {
    let root = scratch();
    assert_eq!(steps::wasm_target(true, format!("{}\n", root.display()).as_bytes()), Ok(()));
    fs::remove_dir_all(root).expect("sample operation succeeds");
}

#[test]
fn absent_wasm_target_explains_both_ways_out() {
    let root = scratch();
    let absent = root.join("absent");
    for (success, output) in [
        (false, root.to_str().expect("sample path is UTF-8")),
        (true, absent.to_str().expect("sample path is UTF-8")),
        (true, ""),
    ] {
        assert_eq!(
            steps::wasm_target(success, output.as_bytes()),
            Err(
                "temper-client-bundle: the browser's bundle needs the wasm32-unknown-unknown target: add it (rustup target add wasm32-unknown-unknown), or build without the browser (TEMPER_INTERNAL_BUNDLE=none)"
            )
        );
    }
    fs::remove_dir_all(root).expect("sample operation succeeds");
}

#[test]
fn commands_keep_jobserver_and_remove_outer_flags() {
    let commands = steps::commands(
        OsStr::new("/tool/cargo"),
        Path::new("/work"),
        Path::new("/target"),
        Path::new("/out"),
        ("web", "web"),
    );
    for command in &commands[..2] {
        assert_eq!(command.program, "/tool/cargo");
        assert_eq!(command.directory, Path::new("/work"));
    }
    assert_eq!(commands[2].program, "/target/bundle/release/skein-ui-bundle");
    assert_eq!(commands[2].directory, Path::new("/work"));
    for command in &commands[..2] {
        assert_eq!(command.remove, ["CARGO_ENCODED_RUSTFLAGS", "RUSTFLAGS", "RUSTC_WORKSPACE_WRAPPER", "CLIPPY_ARGS"]);
        assert_eq!(
            command.set,
            [("CARGO_TARGET_DIR", "/target/bundle".into()), ("CARGO_RESOLVER_FEATURE_UNIFICATION", "selected".into()),]
        );
    }
    assert_eq!(commands[2].remove.len(), 0);
    assert_eq!(commands[2].set.len(), 0);
}

#[test]
fn nested_build_uses_the_shipped_page_and_keeps_the_shell_assets() {
    for (profile, output) in [("dev", "debug"), ("web", "web")] {
        let commands = steps::commands(
            OsStr::new("cargo"),
            Path::new("/work"),
            Path::new("/target"),
            Path::new("/out"),
            (profile, output),
        );
        assert_eq!(
            commands[0].args,
            [
                "build",
                "--locked",
                "--target",
                "wasm32-unknown-unknown",
                "-p",
                "temper-client-web-page",
                "--profile",
                profile,
            ]
        );
        assert_eq!(commands[1].args, ["build", "--locked", "--release", "-p", "skein-ui-bundle"]);
        let bundle = &commands[2].args;
        assert!(bundle.windows(2).any(|pair| pair
            == ["--module", &format!("/target/bundle/wasm32-unknown-unknown/{output}/temper_client_web_page.wasm")]));
        assert!(bundle.windows(2).any(|pair| pair == ["--name", "temper_client_web_page"]));
        for (option, file) in [
            ("--page", "page.html"),
            ("--placeholder", "loading.html"),
            ("--placeholder-stylesheet", "loading.css"),
            ("--stylesheet", "temper.css"),
            ("--stylesheet", "task-pages.css"),
            ("--files", "files"),
        ] {
            assert!(
                bundle.windows(2).any(|pair| pair == [option, &format!("/work/crates/temper-client-shell-web/{file}")]),
                "{option} {file}"
            );
        }
        assert_eq!(
            steps::module_dep_info(Path::new("/target"), output),
            PathBuf::from(format!("/target/bundle/wasm32-unknown-unknown/{output}/temper_client_web_page.d"))
        );
    }
}

#[test]
fn the_external_build_selects_the_reader_page_only_for_the_application() {
    let (application, playground) = include_str!("../../../scripts/bundle.sh")
        .split_once("if [ \"$playground\" = false ]; then\n")
        .expect("application build branch")
        .1
        .split_once("\nelse\n")
        .expect("separate playground branch");
    assert!(application.contains("--page \"$shell/page.html\""));
    assert!(!playground.contains("$shell/page.html"));
    for page in [
        include_str!("../../temper-playground-page/playground/index.html"),
        include_str!("../../temper-playground-page/playground/hosted.html"),
    ] {
        assert!(!page.contains("temper-handed-preview"));
    }
}

#[test]
fn dep_info_skips_target_and_unescapes_source_paths() {
    assert_eq!(
        steps::dep_info("/target/module.wasm: /work/main.rs /work/a\\ b.rs \\\n /work/lib.rs\n\n/work/main.rs:\n")
            .expect("sample operation succeeds"),
        vec![PathBuf::from("/work/main.rs"), PathBuf::from("/work/a b.rs"), PathBuf::from("/work/lib.rs")]
    );
}

#[test]
fn malformed_dep_info_is_refused() {
    for source in ["", "no separator", "module: unfinished\\"] {
        assert!(steps::dep_info(source).is_err());
    }
}

#[test]
fn reruns_track_the_workspace_nearest_manifests_and_bundle_inputs() {
    let workspace = scratch();
    let root = workspace.join("temper");
    fs::create_dir_all(root.join("package/src")).expect("sample operation succeeds");
    fs::write(workspace.join("Cargo.toml"), "").expect("sample operation succeeds");
    fs::write(root.join("package/Cargo.toml"), "").expect("sample operation succeeds");
    let expected = [
        "Cargo.toml",
        "Cargo.lock",
        "temper/package/Cargo.toml",
        "temper/package/src/lib.rs",
        "temper/crates/temper-client-shell-web/page.html",
        "temper/crates/temper-client-shell-web/loading.html",
        "temper/crates/temper-client-shell-web/loading.css",
        "temper/crates/temper-client-shell-web/temper.css",
        "temper/crates/temper-client-shell-web/task-pages.css",
        "temper/crates/temper-client-shell-web/files",
    ]
    .map(|path| workspace.join(path))
    .into_iter()
    .collect();
    assert_eq!(steps::rerun_paths(&workspace, &root, &["package/src/lib.rs".into()]), expected);
    fs::remove_dir_all(workspace).expect("sample operation succeeds");
}

#[test]
fn bundle_reads_page_then_files_before_sorted_subdirectories() {
    let root = scratch();
    for path in ["0123456789abcdef/a", "0123456789abcdef/z"] {
        fs::create_dir_all(root.join(path)).expect("sample operation succeeds");
    }
    for path in [
        "index.html",
        "0123456789abcdef/z/z.js",
        "0123456789abcdef/b.js",
        "0123456789abcdef/a/a.js",
        "0123456789abcdef/c.js",
    ] {
        fs::write(root.join(path), "").expect("sample operation succeeds");
    }
    let canonical_root = root.canonicalize().expect("canonicalize bundle root");
    let expected = [
        "index.html",
        "0123456789abcdef/b.js",
        "0123456789abcdef/c.js",
        "0123456789abcdef/a/a.js",
        "0123456789abcdef/z/z.js",
    ]
    .map(|path| (path.to_owned(), canonical_root.join(path)))
    .into();
    assert_eq!(
        steps::bundle(&root).expect("sample operation succeeds"),
        steps::Bundle { digest: "0123456789abcdef".into(), files: expected }
    );
    fs::remove_dir_all(root).expect("sample operation succeeds");
}

#[test]
fn bundle_requires_one_lowercase_hex_digest_directory() {
    for directories in [vec![], vec!["ABCDEF0123456789"], vec!["short"], vec!["0123456789abcdef", "fedcba9876543210"]] {
        let root = scratch();
        fs::write(root.join("index.html"), "").expect("sample operation succeeds");
        for directory in directories {
            fs::create_dir(root.join(directory)).expect("sample operation succeeds");
        }
        assert!(steps::bundle(&root).is_err());
        fs::remove_dir_all(root).expect("sample operation succeeds");
    }
}

#[test]
fn source_quotes_paths_and_embeds_two_sample_files() {
    let bundle = steps::Bundle {
        digest: "0123456789abcdef".into(),
        files: vec![
            ("index.html".into(), "/sample/index.html".into()),
            ("0123456789abcdef/boot.js".into(), "/sample/quote\"/boot.js".into()),
        ],
    };
    assert_eq!(
        steps::source(&bundle),
        "pub const FILES: &[(&str, &[u8])] = &[\n    (\"index.html\", include_bytes!(\"/sample/index.html\")),\n    (\"0123456789abcdef/boot.js\", include_bytes!(\"/sample/quote\\\"/boot.js\")),\n];\npub const DIGEST: Option<&str> = Some(\"0123456789abcdef\");\n"
    );
}

#[test]
fn none_source_has_no_files_or_digest() {
    assert_eq!(steps::NO_BUNDLE, "pub const FILES: &[(&str, &[u8])] = &[];\npub const DIGEST: Option<&str> = None;\n");
}
