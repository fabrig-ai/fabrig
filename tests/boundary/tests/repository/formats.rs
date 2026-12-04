//! Released format fixtures keep their paths and bytes
//! (temper/docs/design/protocol/configuration/file-formats.md, 7).

use std::path::Path;

use fabrig_boundary::formats::{FOLLOW_WAY_REWRITE, FORMATS, Files, SETTINGS_FOLD, check, current, git, history_base};

use super::support::snapshot;

fn landed(root: &Path, base: &str) -> Files {
    let mut args = vec!["ls-tree", "-r", "--name-only", "-z", base, "--"];
    args.extend(FORMATS);
    let listed = git(root, &args).expect("list landed fixtures");
    listed
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| {
            let path = std::str::from_utf8(path).expect("Git path is UTF-8");
            let bytes = git(root, &["show", &format!("{base}:{path}")]).expect("read landed fixture bytes");
            (path.to_owned(), bytes)
        })
        .collect()
}

#[test]
fn released_format_fixtures_are_frozen() {
    let snapshot = snapshot();
    let root = snapshot.root();
    let base = history_base(root, true, "format fixture");
    let landed = landed(root, &base);
    let failures = check(&landed, &current(snapshot, &landed), &[SETTINGS_FOLD, FOLLOW_WAY_REWRITE]);
    assert!(failures.is_empty(), "base {base}:\n{}", failures.join("\n"));
}
