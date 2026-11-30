use crate::{Pin, universe};
use std::fs;

const NAMES: &[&str] = &["test-min", "test-boot"];
const TARGETS: &[(&str, &str, &[&str])] = &[
    ("test-min", "apt", &[]),
    (
        "test-boot",
        "apt",
        &[
            "efibootmgr",
            "git",
            "incus-agent",
            "linux-image-amd64",
            "mmdebstrap",
            "openssh-server",
            "systemd",
            "systemd-container",
            "tiny-initramfs",
            "uidmap",
        ],
    ),
];
#[test]
fn the_committed_pin_names_test_min_and_test_boot() {
    let pin = Pin::committed();
    let names: Vec<&str> = pin.targets.iter().map(|target| &*target.name).collect();
    assert_eq!(names, NAMES);
    for &(name, variant, request) in TARGETS {
        let target = pin.target(name).unwrap();
        let names: Vec<&str> = target.request.iter().map(AsRef::as_ref).collect();
        assert_eq!((&*target.variant, names.as_slice()), (variant, request), "{name}");
    }
}

#[test]
fn the_kept_universe_lives_beside_the_pin() {
    const RELEASE_SEPARATOR: &[u8] = b"\n\n";
    let path = universe();
    assert!(path.ends_with("testing/hearth-test-mirror/mirror/universe"), "{}", path.display());
    assert!(path.is_file(), "{}", path.display());
    let bytes = fs::read(path).expect("committed universe");
    assert!(bytes.windows(RELEASE_SEPARATOR.len()).any(|pair| pair == RELEASE_SEPARATOR), "release stanza separator");
}
