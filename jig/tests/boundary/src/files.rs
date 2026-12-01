//! The paths given to the kit's checks and the bytes at those paths.

use std::{
    io::{self, Read},
    path::Path,
    sync::OnceLock,
};

type ReadBytes<'a> = dyn Fn(&Path) -> Result<&'a [u8], &'a io::Error> + Send + Sync + 'a;
type IsFile<'a> = dyn Fn(&Path) -> bool + Send + Sync + 'a;

/// The listed files and named reads of one tree, relative to `root`.
pub struct Files<'a> {
    root: &'a Path,
    paths: &'a [String],
    bytes: Box<ReadBytes<'a>>,
    is_file: Box<IsFile<'a>>,
}

impl<'a> Files<'a> {
    /// `paths` lists files in sorted, unique order, without following symlinked directories.
    /// Named lookups can also ask for paths that aren't listed.
    #[must_use]
    pub fn new(
        root: &'a Path,
        paths: &'a [String],
        bytes: impl Fn(&Path) -> Result<&'a [u8], &'a io::Error> + Send + Sync + 'a,
        is_file: impl Fn(&Path) -> bool + Send + Sync + 'a,
    ) -> Self {
        Self { root, paths, bytes: Box::new(bytes), is_file: Box::new(is_file) }
    }

    pub(crate) fn root(&self) -> &'a Path {
        self.root
    }

    pub(crate) fn under<'d>(&self, directory: &'d Path) -> impl Iterator<Item = &'a Path> + use<'a, 'd> {
        self.paths.iter().map(Path::new).filter(move |path| *path != directory && path.starts_with(directory))
    }

    pub(crate) fn bytes(&self, path: &Path) -> Result<&'a [u8], &'a io::Error> {
        (self.bytes)(path)
    }

    pub(crate) fn is_file(&self, path: &Path) -> bool {
        (self.is_file)(path)
    }

    pub(crate) fn text(&self, path: &Path) -> Result<&'a str, &'a io::Error> {
        text(self.bytes(path)?)
    }
}

pub(crate) fn text(bytes: &[u8]) -> Result<&str, &'static io::Error> {
    static INVALID_UTF8: OnceLock<io::Error> = OnceLock::new();
    std::str::from_utf8(bytes).map_err(|_| {
        INVALID_UTF8.get_or_init(|| b"\xff".as_slice().read_to_string(&mut String::new()).expect_err("invalid UTF-8"))
    })
}

#[cfg(test)]
mod walked;
#[cfg(test)]
pub(crate) use walked::Walked;
