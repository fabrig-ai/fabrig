use super::directory;
use hearth_test_mirror::Pin;
use std::{fs, path::Path};

const ARCHIVE: &str = "20261017T143929Z";
const PINNED_ARCHIVE: &str = "\"archive\": \"20261017T143929Z\"";
#[test]
fn the_test_repository_names_the_pin_s_snapshot_timestamp() {
    let pin = Pin::committed();
    let fleet = fs::read_to_string(directory().join("fleet.json")).expect("test repository fleet");
    assert_eq!(&*pin.archive, ARCHIVE);
    assert!(fleet.contains(PINNED_ARCHIVE), "debian.snapshot.archive is the committed pin's timestamp");
}
const BOOT_PACKAGES: &[&str] = &[
    "\"efibootmgr\": {}",
    "\"git\": {}",
    "\"incus-agent\": {}",
    "\"linux-image-amd64\": {}",
    "\"mmdebstrap\": {}",
    "\"openssh-server\": {}",
    "\"systemd\": {}",
    "\"systemd-container\": {}",
    "\"tiny-initramfs\": {}",
    "\"uidmap\": {}",
];
#[test]
fn the_boot_task_declares_test_boot_s_request() {
    let boot = fs::read_to_string(directory().join("tasks/boot/task.json")).expect("test repository boot task");
    for package in BOOT_PACKAGES {
        assert!(boot.contains(package), "the boot task declares {package}");
    }
}
const FILES: &[&str] = &[
    "envs/boot.json",
    "envs/min.json",
    "fleet.json",
    "hosts/test/test-boot.json",
    "hosts/test/test-min.json",
    "hosts/test/test.json",
    "tasks/boot/task.json",
    "tasks/hearth/task.json",
];
#[test]
fn the_test_repository_holds_the_eight_files_above_and_nothing_else() {
    assert_eq!(files(&directory()), FILES);
}

fn files(root: &Path) -> Vec<String> {
    let mut pending = vec![root.to_path_buf()];
    let mut files = Vec::new();
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir).expect("test repository directory") {
            let path = entry.expect("test repository entry").path();
            if path.is_dir() {
                pending.push(path);
            } else {
                files.push(
                    path.strip_prefix(root).expect("entry below the root").to_str().expect("UTF-8 path").to_owned(),
                );
            }
        }
    }
    files.sort();
    files
}
