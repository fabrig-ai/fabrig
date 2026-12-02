//! ripgrep's pinned builds (temper/docs/design/protocol/setup/owned.md, 6).
use crate::{
    Origin,
    fetch::{Failure, Named, Pin},
    joined,
};
use alloc::boxed::Box;

pub use crate::fetch::Build;
pub use skein_forge::forgejo::pin::Platform;

pub const VERSION: &str = "16.0.0";

const LINUX_AMD64: Build = Build {
    platform: "linux-amd64",
    digest: [
        0xa6, 0x0f, 0x4a, 0xd2, 0x20, 0x6c, 0xb0, 0x23, 0x4c, 0x07, 0x7d, 0x97, 0x89, 0x23, 0x1f, 0xd8, 0xa0, 0xf9,
        0x89, 0x5f, 0xf2, 0xe2, 0xdb, 0xbb, 0x3d, 0x2c, 0x94, 0x4d, 0xc1, 0x4b, 0x26, 0x13,
    ],
    bytes: 5_220_648,
};
const LINUX_ARM64: Build = Build {
    platform: "linux-arm64",
    digest: [
        0xf2, 0xd1, 0x63, 0xba, 0x90, 0x97, 0x15, 0x81, 0x88, 0x90, 0xc7, 0x54, 0xb4, 0xfa, 0xef, 0x6c, 0xff, 0x0d,
        0x67, 0x02, 0x5b, 0x50, 0x35, 0x77, 0xa4, 0x70, 0x0f, 0x81, 0x77, 0xb8, 0xdc, 0x12,
    ],
    bytes: 4_371_944,
};
const DARWIN_ARM64: Build = Build {
    platform: "darwin-arm64",
    digest: [
        0xde, 0x3a, 0x7a, 0xa9, 0x33, 0xfb, 0x5f, 0x2d, 0xdf, 0xcb, 0xf6, 0x04, 0x3b, 0x42, 0x76, 0xfe, 0x59, 0xd0,
        0xdf, 0x08, 0xbc, 0x91, 0xd9, 0x00, 0x3e, 0x64, 0x05, 0x0e, 0x83, 0x4e, 0x4b, 0x24,
    ],
    bytes: 3_833_536,
};

/// Selects the build for the shell's platform and architecture.
pub fn build(platform: Platform, machine: &str) -> Result<&'static Build, Failure> {
    match platform {
        Platform::Linux => match machine {
            "x86_64" => Ok(&LINUX_AMD64),
            "aarch64" => Ok(&LINUX_ARM64),
            _ => Err(Failure::Architecture(machine.as_bytes().into())),
        },
        Platform::Macos => match machine {
            "aarch64" => Ok(&DARWIN_ARM64),
            _ => Err(Failure::Architecture(machine.as_bytes().into())),
        },
    }
}

/// `<cache>/ripgrep/VERSION`, the directory the box appends to its agents' PATH.
#[must_use]
pub fn directory(cache: &[u8]) -> Box<[u8]> {
    let cache = match cache.strip_suffix(b"/") {
        Some(cache) => cache,
        None => cache,
    };
    joined(&[cache, b"/ripgrep/", VERSION.as_bytes()])
}

/// `<cache>/ripgrep/VERSION/rg`.
#[must_use]
pub fn file(cache: &[u8]) -> Box<[u8]> {
    joined(&[&directory(cache), b"/rg"])
}

/// The release's one packed binary request, from fabrig.ai alone.
#[must_use]
pub fn pin(cache: &[u8], build: &Build) -> Pin {
    Pin {
        binary: Named::Ripgrep,
        origin: Origin { host: b"fabrig.ai".as_slice().into(), port: 443 },
        path: joined(&[
            b"/temper/ripgrep/",
            VERSION.as_bytes(),
            b"/rg-",
            VERSION.as_bytes(),
            b"-",
            build.platform.as_bytes(),
            b".zst",
        ]),
        digest: build.digest,
        file: file(cache),
        packed: true,
    }
}

#[cfg(test)]
mod tests;
