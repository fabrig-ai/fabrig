//! Kept host-tool contracts, contiguous versions and breaking floors
//! (temper/docs/design/protocol/wires.md, 7 and 11).

use std::fs;

use fabrig_boundary::host_tools::{CONTRACT, Files, check, current};

#[test]
fn contract_mutations_preserve_history_and_contiguous_versions() {
    let base =
        Files::from([("host-tools-v1.txt".to_owned(), b"landed\n".to_vec()), ("floor".to_owned(), b"1\n".to_vec())]);
    let mut tree = base.clone();
    tree.insert("host-tools-v1.txt".to_owned(), b"edited\n".to_vec());
    assert_eq!(check(&base, &tree), ["landed contract changed or removed: host-tools-v1.txt"]);

    tree.clear();
    assert!(check(&base, &tree).contains(&"landed contract changed or removed: host-tools-v1.txt".to_owned()));

    tree = base.clone();
    tree.insert("host-tools-v3.txt".to_owned(), b"new\n".to_vec());
    assert_eq!(check(&base, &tree), ["missing kept contract: host-tools-v2.txt"]);

    tree.remove("host-tools-v3.txt");
    tree.insert("host-tools-v2.txt".to_owned(), b"new\n".to_vec());
    assert!(check(&base, &tree).is_empty(), "a new version preserves the base and fills the sequence");
}

#[test]
fn floor_mutations_require_a_breaking_move_and_never_lower_the_floor() {
    let scratch = skein_scratch::Scratch::new("host-tools-floor");
    let root = scratch.path();
    let directory = root.join(CONTRACT);
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("host-tools-v1.txt"), b"one\n").unwrap();
    fs::write(directory.join("floor"), b"1\n").unwrap();
    let base = current(root);
    fs::write(directory.join("host-tools-v2.txt"), b"two\n").unwrap();
    assert!(check(&base, &current(root)).is_empty(), "a compatible version keeps the floor");
    fs::write(directory.join("floor"), b"2\n").unwrap();
    assert_eq!(
        check(&base, &current(root)),
        [
            "contract/floor 2 passes previous version 1: add host-tools-v2.breaking with the reason, or keep the floor at or below 1"
        ]
    );
    fs::write(directory.join("host-tools-v2.breaking"), b"The old meaning cannot be preserved.\n").unwrap();
    assert!(check(&base, &current(root)).is_empty(), "the declared break moves the floor to the new version");
    fs::write(directory.join("floor"), b"1\n").unwrap();
    assert_eq!(check(&base, &current(root)), ["host-tools-v2.breaking requires contract/floor 2, not 1"]);
    fs::write(directory.join("floor"), b"2\n").unwrap();
    let raised = current(root);
    fs::write(directory.join("floor"), b"1\n").unwrap();
    assert_eq!(check(&raised, &current(root)), ["contract/floor lowered from 2 to 1"]);
    fs::write(directory.join("floor"), b"3\n").unwrap();
    assert_eq!(check(&raised, &current(root)), ["contract/floor 3 exceeds current version 2"]);
    for invalid in [b"0\n".as_slice(), b"01\n", b"1", b"1\n\n"] {
        fs::write(directory.join("floor"), invalid).unwrap();
        assert_eq!(check(&base, &current(root)), ["contract/floor must be one positive decimal line"]);
    }
    fs::remove_file(directory.join("floor")).unwrap();
    assert_eq!(check(&base, &current(root)), ["missing contract/floor"]);
    fs::write(directory.join("floor"), b"2\n").unwrap();
    fs::write(directory.join("host-tools-v2.breaking"), b"\n").unwrap();
    assert_eq!(check(&base, &current(root)), ["host-tools-v2.breaking must hold the breaking move's reason"]);
}
