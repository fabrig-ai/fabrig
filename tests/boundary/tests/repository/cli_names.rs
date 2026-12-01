//! Declared environment names (skein/docs/foundation/cli.md, 5 and 9, check 5).
//! Declarations come from tracked `<tree>/<directory>/<crate>/reference/*-env.md`
//! outside `docs/`. The use scan skips `docs/` and crate references ending in
//! `-args.md` or `-env.md`. The remaining tracked UTF-8 files name only
//! variables declared by their tree, in the set their names say.
//! Owner-set constants are Rust constants, not variables. Every declaration is
//! read or set outside the excluded documents.
//! Each file is split into maximal ASCII words in one pass, looking each word up
//! among the trees' prefixes and declared names (cli.md, 9, check 5).
//! The document parser reads skein/docs/design/runtime/shell-table.md, 1.3's headings and
//! `**Set:**` items alone; the meeting test checks its rendered form.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Command;

use fabrig_boundary::{
    cli::{Exception, judged},
    cli_names::{Matcher, Names, TREES},
    snapshot::{Snapshot, Stored},
};

use super::support;

// The check and its fixtures name tokens that must not count as uses.
const OWN: &[&str] = &[
    "tests/boundary/tests/cli_names.rs",
    "tests/boundary/tests/repository/cli_names.rs",
    "tests/boundary/src/cli_names.rs",
];

const EXCEPTIONS: &[Exception] = &[
    Exception { what: "HEARTH_BLESS", until: "hearth's round" },
    Exception { what: "HEARTH_RECORD", until: "hearth's round" },
    Exception { what: "HEARTH_TASKS", until: "hearth's round" },
    Exception { what: "JIG_CORE_SETTINGS_SEEDS", until: "jig's round" },
    Exception { what: "JIG_ONLY", until: "jig's round" },
    Exception { what: "JIG_SETTINGS_PROPOSALS_SEED", until: "jig's round" },
    Exception { what: "JIG_SOURCE_CHECK", until: "jig's round" },
    Exception { what: "JIG_TEST_BUNDLE", until: "jig's round" },
    Exception { what: "JIG_WORLD_TRACE", until: "jig's round" },
    Exception { what: "JIG_WRAPPER", until: "jig's round" },
    Exception { what: "SKEIN_CODEGEN_WRITE", until: "skein's round" },
    Exception { what: "SKEIN_FORGEJO", until: "skein's round" },
    Exception { what: "SKEIN_LISTENER_TEST", until: "skein's round" },
    Exception { what: "SKEIN_STARVED_PASS_CHILD", until: "skein's round" },
    Exception { what: "SKEIN_STARVED_REFEREE_CHILD", until: "skein's round" },
    Exception { what: "SKEIN_TEST_CHROMIUM", until: "skein's round" },
    Exception { what: "SKEIN_TEST_IGNORED_HANGUP", until: "skein's round" },
    Exception { what: "SKEIN_TEST_LIVE_ANTHROPIC_KEY", until: "skein's round" },
    Exception { what: "SKEIN_TEST_LIVE_ANTHROPIC_MODEL", until: "skein's round" },
    Exception { what: "SKEIN_TEST_LIVE_CA_FILE", until: "skein's round" },
    Exception { what: "SKEIN_TEST_LIVE_OPENAI_AUTH", until: "skein's round" },
    Exception { what: "SKEIN_TEST_LIVE_OPENAI_MODEL", until: "skein's round" },
    Exception { what: "SKEIN_UI_EXAMPLE_BUNDLE", until: "skein's round" },
    Exception { what: "SKEIN_UPDATE_GOLDENS", until: "skein's round" },
    Exception { what: "SKEIN_ZERO_PATIENCE_CHILD", until: "skein's round" },
    Exception { what: "SMITH_BENCH_NONCE", until: "smith's round" },
    Exception { what: "SMITH_BENCH_PAIR_REQUEST", until: "smith's round" },
    Exception { what: "SMITH_BENCH_PAIR_ROOT", until: "smith's round" },
    Exception { what: "SMITH_FIXTURE_TOKEN", until: "smith's round" },
    Exception { what: "SMITH_FIXTURE_WALL_MS", until: "smith's round" },
    Exception { what: "SMITH_HOST_ID_SERIAL", until: "smith's round" },
    Exception { what: "SMITH_HOST_ID_TEST", until: "smith's round" },
    Exception { what: "SMITH_LIVE", until: "smith's round" },
    Exception { what: "SMITH_LIVE_CLAUDE", until: "smith's round" },
    Exception { what: "SMITH_MCP_SECRET", until: "smith's round" },
    Exception { what: "SMITH_REPORT_TEST_KEY", until: "smith's round" },
    Exception { what: "SMITH_REPOSITORY_REPLAY_ROOT", until: "smith's round" },
    Exception { what: "SMITH_SMOKE_NONCE_012", until: "smith's round" },
    Exception { what: "SMITH_TEST_ENVIRONMENT", until: "smith's round" },
    Exception { what: "SMITH_TEST_LIVE_GIT_REMOTE", until: "smith's round" },
    Exception { what: "SMITH_UNSET_FIXTURE", until: "smith's round" },
];

fn reference_tree<'a>(path: &'a str, suffix: &str) -> Option<&'a str> {
    if !path.ends_with(suffix) {
        return None;
    }
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        [tree, directory, _, "reference", _] if *directory != "docs" && TREES.iter().any(|(name, _)| name == tree) => {
            Some(tree)
        }
        _ => None,
    }
}

fn document_tree(path: &str) -> Option<&str> {
    reference_tree(path, "-env.md")
}

fn skip_use_scan(path: &str) -> bool {
    path.split('/').any(|part| part == "docs")
        || document_tree(path).is_some()
        || reference_tree(path, "-args.md").is_some()
}

#[test]
fn reference_document_paths() {
    let cases = [
        ("temper/crates/temper-box-shell/reference/temper-box-env.md", Some("temper"), true),
        ("temper/crates/temper-box-shell/reference/temper-box-args.md", None, true),
        ("smith/benchmarks/tasks/fixtures/01-backoff/reference/README.md", None, false),
        ("temper/crates/temper-box-shell/reference/README.md", None, false),
        ("temper/docs/help/reference/commands.md", None, true), // Skipped as docs, not as a crate reference.
        ("temper/crates/temper-box-shell/src/table.rs", None, false),
        ("temper/docs/help/reference/commands-env.md", None, true),
        ("temper/docs/design/cli/temper-box-env.md", None, true),
        ("temper/crates/temper-box-shell/data/reference/example-env.md", None, false),
        ("other/crates/tool/reference/tool-env.md", None, false),
    ];
    for (path, tree, skipped) in cases {
        assert_eq!(document_tree(path), tree, "declaration document: {path}");
        assert_eq!(skip_use_scan(path), skipped, "skip use scan: {path}");
    }
}

struct Scan {
    names: Names,
    skipped: Vec<String>,
    read: usize,
}

/// Documents are read first, then sources once each, using git's tracked paths.
/// A symlink contributes its target's text, without following it outside the tree.
fn scan(snapshot: &Snapshot) -> Result<Scan, String> {
    let mut scan = Scan { names: Names::default(), skipped: Vec::new(), read: 0 };
    for path in snapshot.paths() {
        if let Some(tree) = document_tree(path) {
            let text = snapshot.text(Path::new(path)).map_err(|why| format!("{path}: {why}"))?;
            scan.names.document(tree, text).map_err(|why| format!("{path}: {why}"))?;
        }
    }
    let matcher = Matcher::new(TREES, scan.names.declared());
    for path in snapshot.paths() {
        if OWN.contains(&path.as_str()) || skip_use_scan(path) {
            continue;
        }
        let bytes = match snapshot.stored(Path::new(path)).map_err(|why| format!("{path}: {why}"))? {
            Stored::File(bytes) | Stored::Symlink(bytes) => bytes,
            Stored::Other => return Err(format!("{path}: neither a file nor a symlink")),
        };
        match std::str::from_utf8(bytes) {
            Ok(text) => {
                scan.read += 1;
                scan.names.file(text, &matcher);
            }
            Err(_) => scan.skipped.push(path.to_owned()),
        }
    }
    Ok(scan)
}

#[test]
fn a_non_utf8_file_is_skipped_and_counted() {
    let scratch = skein_scratch::Scratch::new("cli-names-invalid-utf8");
    let root = scratch.path();
    fs::write(root.join("bad.rs"), b"\xffJIG_BAD\xfe").expect("writing a non-UTF-8 file");
    fs::write(root.join("ok.rs"), "JIG_OK\n").expect("writing a UTF-8 file");
    let snapshot = Snapshot::walked(root).expect("the scratch paths");
    let scan = scan(&snapshot).expect("scanning source files");
    assert_eq!(scan.skipped, ["bad.rs"]);
    assert_eq!(scan.read, 1);
    assert_eq!(scan.names.findings(TREES), ["JIG_OK"]);
}

#[test]
fn a_retargeted_source_link_is_read_as_text_but_a_document_link_is_followed() {
    let scratch = skein_scratch::Scratch::new("cli-names-retargeted-symlink");
    let root = scratch.path();
    let git = |args: &[&str]| {
        let output = Command::new("git").current_dir(root).args(args).output().expect("running git");
        assert!(
            output.status.success(),
            "git {args:?}: {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
    };
    git(&["init", "-q"]);
    let reference = "jig/crates/tool/reference/tool-env.md";
    fs::create_dir_all(root.join("jig/crates/tool/reference")).expect("the declaration directory");
    fs::write(root.join("declarations"), "### `JIG_AFTER`\n- **Set:** public\n").expect("writing the declaration");
    symlink("../../../../declarations", root.join(reference)).expect("the declaration symlink");
    let link = root.join("link");
    symlink("JIG_BEFORE", &link).expect("the staged source target");
    git(&["add", "--", reference, "link"]);
    fs::remove_file(&link).expect("removing the staged link");
    symlink("JIG_AFTER", &link).expect("the new source target");

    let snapshot = Snapshot::tracked(root).expect("the scratch paths");
    let scan = scan(&snapshot).expect("scanning the two symlinks");
    assert_eq!(scan.read, 1);
    assert_eq!(scan.skipped, [] as [String; 0]);
    assert_eq!(scan.names.tokens.iter().map(String::as_str).collect::<Vec<_>>(), ["JIG_AFTER"]);
    assert_eq!(scan.names.findings(TREES), [] as [String; 0]);
}

#[test]
fn every_name_is_declared() {
    let scan = scan(support::snapshot()).expect("the workspace's names read");
    eprintln!("Read {} UTF-8 source files; skipped {} non-UTF-8 files.", scan.read, scan.skipped.len());
    let findings = scan.names.findings(TREES);
    if let Some(why) = judged("declared names", &findings, EXCEPTIONS) {
        panic!("{why}");
    }
}
