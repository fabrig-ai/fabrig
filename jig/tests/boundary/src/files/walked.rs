//! Collect a scratch tree for the same checks that take a supplied list.

use super::Files;
use std::{collections::BTreeMap, fs, io, path::Path};

pub(crate) struct Walked<'a> {
    root: &'a Path,
    paths: Vec<String>,
    bytes: BTreeMap<String, io::Result<Vec<u8>>>,
    missing: io::Error,
}

fn walk(root: &Path, directory: &Path, paths: &mut Vec<String>) {
    for entry in fs::read_dir(root.join(directory)).expect("fixture directory is readable") {
        let entry = entry.expect("fixture entry is readable");
        let path = directory.join(entry.file_name());
        let kind = entry.file_type().expect("fixture entry has a type");
        if kind.is_dir() {
            walk(root, &path, paths);
        } else if kind.is_file() || kind.is_symlink() {
            paths.push(path.to_str().expect("fixture path is UTF-8").to_owned());
        }
    }
}

impl<'a> Walked<'a> {
    pub(crate) fn new(root: &'a Path) -> Self {
        let mut paths = Vec::new();
        walk(root, Path::new(""), &mut paths);
        paths.sort_unstable();
        let bytes = paths.iter().map(|path| (path.clone(), fs::read(root.join(path)))).collect();
        let missing = io::Error::from(io::ErrorKind::NotFound);
        Self { root, paths, bytes, missing }
    }

    pub(crate) fn files(&self) -> Files<'_> {
        self.with_paths(&self.paths)
    }

    pub(crate) fn with_paths<'b>(&'b self, paths: &'b [String]) -> Files<'b> {
        Files::new(
            self.root,
            paths,
            |path| self.bytes.get(path.to_str().expect("fixture path is UTF-8")).ok_or(&self.missing)?.as_deref(),
            |path| self.root.join(path).is_file(),
        )
    }
}
