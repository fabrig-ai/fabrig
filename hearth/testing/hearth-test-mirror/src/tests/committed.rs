use crate::Pin;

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
