//! The repository step's `fixture_paths` checks (tools/repository-step/design.md, 2).

use std::{fs, path::Path, process::Command};

use fabrig_boundary::fixture_paths::{codec_golden_outside_kept_places, compiled_fixture_path};

fn tracked_files() -> Vec<String> {
    let root = skein_scratch::paths::workspace();
    let output =
        Command::new("git").arg("-C").arg(&root).args(["ls-files", "-z"]).output().expect("list tracked files");
    assert!(output.status.success(), "git ls-files: {}: {}", output.status, String::from_utf8_lossy(&output.stderr));
    output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|raw| std::str::from_utf8(raw).expect("tracked path is UTF-8").to_owned())
        .collect()
}

fn tracked_source(root: &Path, path: &str) -> String {
    let absolute = root.join(path);
    let metadata = fs::symlink_metadata(&absolute).unwrap_or_else(|why| panic!("{path}: {why}"));
    let bytes = if metadata.is_symlink() {
        fs::read_link(&absolute).unwrap_or_else(|why| panic!("{path}: {why}")).into_os_string().into_encoded_bytes()
    } else {
        fs::read(&absolute).unwrap_or_else(|why| panic!("{path}: {why}"))
    };
    String::from_utf8(bytes).unwrap_or_else(|why| panic!("{path}: {why}"))
}

#[test]
fn fixture_writers_find_paths_at_run_time() {
    let root = skein_scratch::paths::workspace();
    let mut offenders = Vec::new();
    for path in tracked_files() {
        if Path::new(&path).extension().is_none_or(|extension| extension != "rs")
            || matches!(
                path.as_str(),
                "tests/boundary/tests/fixture_paths.rs"
                    | "tests/boundary/src/fixture_paths.rs"
                    | "tests/boundary/tests/repository/fixture_paths.rs"
            )
        {
            continue;
        }
        if compiled_fixture_path(&tracked_source(&root, &path)) {
            offenders.push(path);
        }
    }
    assert!(
        offenders.is_empty(),
        "Fixture writers must use skein_scratch::paths at run time, not a compiled manifest path:\n{}",
        offenders.join("\n")
    );
}

fn identifier_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

#[test]
fn kits_find_built_binaries() {
    let root = skein_scratch::paths::workspace();
    let mut offenders = Vec::new();
    for path in tracked_files() {
        if Path::new(&path).extension().is_none_or(|extension| extension != "rs")
            || path == "skein/testing/skein-scratch/src/paths.rs"
        {
            continue;
        }
        let mut parts = path.split('/');
        let _tree = parts.next();
        if parts.next() != Some("testing") || parts.nth(1) != Some("src") {
            continue;
        }
        let source = tracked_source(&root, &path);
        for (offset, name) in source.match_indices("paths") {
            let before = &source[..offset];
            if before.ends_with(identifier_char) {
                continue;
            }
            let suffix = source[offset + name.len()..].trim_start();
            if suffix
                .strip_prefix("::")
                .and_then(|rest| rest.trim_start().strip_prefix("binary"))
                .is_some_and(|rest| !rest.starts_with(identifier_char))
            {
                let line = before.matches('\n').count() + 1;
                offenders.push(format!("{path}:{line}"));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "Kits must use paths::built(package, name), not paths::binary:\n{}",
        offenders.join("\n")
    );
}

#[test]
fn only_kept_codec_goldens_are_tracked() {
    let offenders: Vec<_> = tracked_files().into_iter().filter(|path| codec_golden_outside_kept_places(path)).collect();
    assert!(
        offenders.is_empty(),
        "Codec golden files belong only in skein/tests/codec/golden:\n{}",
        offenders.join("\n")
    );
}
