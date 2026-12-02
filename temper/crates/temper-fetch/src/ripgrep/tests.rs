use super::*;

#[test]
fn each_supported_architecture_selects_its_release_build() {
    for (platform, machine, name) in [
        (Platform::Linux, "x86_64", "linux-amd64"),
        (Platform::Linux, "aarch64", "linux-arm64"),
        (Platform::Macos, "aarch64", "darwin-arm64"),
    ] {
        assert_eq!(build(platform, machine).expect("supported ripgrep build").platform, name);
    }
}

#[test]
fn unsupported_architectures_are_refused_by_name() {
    for (platform, machine) in [(Platform::Macos, "x86_64"), (Platform::Linux, "riscv64")] {
        assert_eq!(
            build(platform, machine).expect_err("unsupported machine"),
            Failure::Architecture(machine.as_bytes().into())
        );
    }
}

#[test]
fn the_release_pin_requests_one_packed_binary() {
    let pin = pin(b"/c/", &LINUX_AMD64);
    assert_eq!(pin.binary, Named::Ripgrep);
    assert_eq!(pin.origin.host.as_ref(), b"fabrig.ai");
    assert_eq!(pin.origin.port, 443);
    assert_eq!(pin.path.as_ref(), b"/temper/ripgrep/16.0.0/rg-16.0.0-linux-amd64.zst");
    assert_eq!(pin.digest, LINUX_AMD64.digest);
    assert_eq!(pin.file.as_ref(), b"/c/ripgrep/16.0.0/rg");
    assert!(pin.packed);
}

#[test]
fn cache_paths_drop_a_trailing_slash() {
    for cache in [b"/c".as_slice(), b"/c/"] {
        assert_eq!(directory(cache).as_ref(), b"/c/ripgrep/16.0.0");
        assert_eq!(file(cache).as_ref(), b"/c/ripgrep/16.0.0/rg");
    }
}
