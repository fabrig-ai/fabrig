//! Fixtures for one tree's reads (tools/repository-step/design.md, 2.1).

use fabrig_boundary::snapshot::{Snapshot, Stored};
use skein_scratch::Scratch;
use std::io::ErrorKind;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Command;
use std::{fs, ptr};

fn assert_sync<T: Sync>() {}

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git").arg("-C").arg(root).args(args).output().expect("start fixture Git");
    assert!(output.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&output.stderr));
}

#[test]
fn tracked_lists_only_the_index_but_reads_unlisted_files() {
    assert_sync::<Snapshot>();
    let scratch = Scratch::new("snapshot-tracked");
    let root = scratch.path();
    git(root, &["init", "-q"]);
    fs::create_dir(root.join("a")).expect("fixture directory");
    for path in ["z", "é", "a/bc", "a/b", "line\nbreak"] {
        fs::write(root.join(path), "tracked").expect("tracked fixture");
    }
    git(root, &["add", "."]);
    fs::write(root.join("unlisted"), "not tracked").expect("unlisted fixture");
    fs::remove_file(root.join("z")).expect("remove a tracked working-tree file");

    let snapshot = Snapshot::tracked(root).expect("tracked paths without reading their contents");
    assert_eq!(snapshot.root(), root);
    assert_eq!(snapshot.paths(), ["a/b", "a/bc", "line\nbreak", "z", "é"]);
    assert_eq!(snapshot.under("a"), ["a/b", "a/bc"]);
    assert!(snapshot.under("a/b").is_empty(), "a/b itself is a file, not a path below a/b");
    assert!(snapshot.contains(Path::new("z")));
    assert!(snapshot.contains(&root.join("a/b")));
    let unlisted = Path::new("unlisted");
    assert!(!snapshot.contains(unlisted));
    assert_eq!(snapshot.bytes(unlisted).expect("read unlisted bytes"), b"not tracked");
    assert_eq!(snapshot.text(unlisted).expect("read unlisted text"), "not tracked");
}

#[test]
fn walked_lists_symlinks_without_descending_and_under_matches_components() {
    let scratch = Scratch::new("snapshot-walked");
    let root = scratch.path();
    for directory in ["a/b/d", "a/b-c"] {
        fs::create_dir_all(root.join(directory)).expect("fixture directories");
    }
    for path in ["a/bc", "a/b/c", "a/b/d/e", "a/b-c/x"] {
        fs::write(root.join(path), "walked").expect("walked fixture");
    }
    symlink("a/b", root.join("link")).expect("symlink to a directory");
    symlink("missing", root.join("dangling")).expect("dangling symlink");

    let snapshot = Snapshot::walked(root).expect("walk a scratch directory without Git");
    assert_eq!(snapshot.paths(), ["a/b-c/x", "a/b/c", "a/b/d/e", "a/bc", "dangling", "link"]);
    assert_eq!(snapshot.under("a/b"), ["a/b/c", "a/b/d/e"]);
    assert_eq!(snapshot.under("a"), ["a/b-c/x", "a/b/c", "a/b/d/e", "a/bc"]);
    assert!(snapshot.under("link").is_empty(), "the link's target is not walked");
}

#[test]
fn stored_keeps_link_text_apart_from_the_followed_read() {
    let scratch = Scratch::new("snapshot-stored");
    let root = scratch.path();
    git(root, &["init", "-q"]);
    symlink("old-target", root.join("link")).expect("originally tracked link");
    git(root, &["add", "link"]);
    let snapshot = Snapshot::tracked(root).expect("list the index before changing the link");

    fs::write(root.join("target"), "target bytes").expect("file behind the new link");
    fs::remove_file(root.join("link")).expect("remove the old link");
    symlink("target", root.join("link")).expect("retarget the tracked link");
    symlink("absent", root.join("dangling")).expect("dangling symlink");
    fs::create_dir(root.join("directory")).expect("directory");

    let link = Path::new("link");
    let target = Path::new("target");
    let dangling = Path::new("dangling");
    let directory = Path::new("directory");
    let missing = Path::new("missing");
    assert!(matches!(snapshot.stored(link), Ok(Stored::Symlink(b"target"))));
    assert_eq!(snapshot.bytes(link).expect("follow the new link"), b"target bytes");
    assert!(matches!(snapshot.stored(target), Ok(Stored::File(b"target bytes"))));
    assert!(matches!(snapshot.stored(dangling), Ok(Stored::Symlink(b"absent"))));
    assert!(matches!(snapshot.stored(directory), Ok(Stored::Other)));

    let missing_error = fs::symlink_metadata(root.join(missing)).expect_err("missing path");
    let stored_error = snapshot.stored(missing).err().expect("missing stored path");
    assert_eq!(stored_error.kind(), missing_error.kind());
    assert_eq!(stored_error.to_string(), missing_error.to_string());
    let read_error = fs::read(root.join(dangling)).expect_err("dangling link");
    let followed_error = snapshot.bytes(dangling).expect_err("follow a dangling link");
    assert_eq!(followed_error.kind(), read_error.kind());
    assert_eq!(followed_error.to_string(), read_error.to_string());

    for path in [link, target] {
        assert!(snapshot.is_file(path), "{path:?} leads to a file");
    }
    for path in [directory, dangling, missing] {
        assert!(!snapshot.is_file(path), "{path:?} does not lead to a file");
    }
    fs::remove_file(root.join(link)).expect("remove the link again");
    assert!(matches!(snapshot.stored(link), Ok(Stored::Symlink(b"target"))));
}

#[test]
fn text_preserves_invalid_utf8_bytes_and_the_standard_error() {
    let scratch = Scratch::new("snapshot-text");
    let root = scratch.path();
    let path = Path::new("binary");
    let bytes = b"ok\xff";
    fs::write(root.join(path), bytes).expect("invalid UTF-8 fixture");

    let snapshot = Snapshot::walked(root).expect("walk the fixture");
    let expected = fs::read_to_string(root.join(path)).expect_err("fixture is not UTF-8");
    let error = snapshot.text(path).expect_err("snapshot text rejects invalid UTF-8");
    assert_eq!(error.kind(), ErrorKind::InvalidData);
    assert_eq!(error.to_string(), expected.to_string());
    assert_eq!(snapshot.bytes(path).expect("snapshot retains the bytes"), bytes);
}

#[test]
fn lookups_reject_paths_outside_the_root() {
    let scratch = Scratch::new("snapshot-root");
    let parent = scratch.path();
    let root = parent.join("tree");
    fs::create_dir(&root).expect("snapshot root");
    fs::write(parent.join("x"), "outside").expect("file outside root");
    fs::write(root.join("x"), "inside").expect("file inside root");

    let snapshot = Snapshot::walked(&root).expect("walk the fixture");
    for path in [Path::new("../x"), parent.join("x").as_path()] {
        assert_eq!(snapshot.bytes(path).expect_err("outside bytes").kind(), ErrorKind::InvalidInput);
        assert_eq!(snapshot.text(path).expect_err("outside text").kind(), ErrorKind::InvalidInput);
        assert_eq!(snapshot.stored(path).err().expect("outside stored path").kind(), ErrorKind::InvalidInput);
        assert!(!snapshot.is_file(path));
        assert!(!snapshot.contains(path));
    }
    assert_eq!(snapshot.bytes(&root.join("x")).expect("absolute path inside"), b"inside");
}

#[test]
fn keeps_bytes_text_and_read_errors_from_the_first_lookup() {
    let scratch = Scratch::new("snapshot-kept");
    let root = scratch.path();
    let path = Path::new("file");
    let missing = Path::new("missing");
    let snapshot = Snapshot::walked(root).expect("walk an empty directory");
    fs::write(root.join(path), "first").expect("file appears before first read");
    assert_eq!(snapshot.bytes(path).expect("first bytes"), b"first");
    let error = snapshot.bytes(missing).expect_err("first read fails");
    assert_eq!(error.kind(), ErrorKind::NotFound);

    fs::write(root.join(path), "second").expect("rewrite the file after the first read");
    fs::write(root.join(missing), "now exists").expect("create the missing file");
    assert_eq!(snapshot.bytes(path).expect("kept bytes"), b"first");
    assert_eq!(snapshot.text(&root.join(path)).expect("kept text through an absolute path"), "first");
    assert!(ptr::eq(error, snapshot.bytes(missing).expect_err("kept bytes error")));
    assert!(ptr::eq(error, snapshot.text(missing).expect_err("kept text error")));
}

#[test]
fn metadata_keeps_cargos_failure() {
    let scratch = Scratch::new("snapshot-metadata");
    let root = scratch.path();
    let snapshot = Snapshot::walked(root).expect("walk a root without a Cargo manifest");
    let first = snapshot.metadata().expect_err("no Cargo.toml");
    assert!(first.contains("could not find `Cargo.toml`"), "{first}");
    assert!(first.contains(&root.display().to_string()), "{first}");

    fs::write(root.join("Cargo.toml"), "invalid manifest").expect("Cargo would report a different failure now");
    assert!(ptr::eq(first, snapshot.metadata().expect_err("kept metadata error")));
}

#[test]
fn tracked_at_a_non_checkout_reports_gits_failure() {
    let scratch = Scratch::new("snapshot-no-git");
    let error = Snapshot::tracked(scratch.path()).err().expect("not a Git checkout");
    assert!(error.contains("git ls-files:"), "{error}");
    assert!(error.contains("not a git repository"), "{error}");
}
